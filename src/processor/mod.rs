pub mod pdf;

use iiif_core::{Format, ImageRequest, Limits, Plan, PlanError, Quality, plan};
use libvips_rs::{VipsApp, VipsImage, ops};

#[derive(Debug)]
pub enum ProcessError {
    /// Invalid request for this image (HTTP 400).
    BadRequest(String),
    /// Output format the server can't produce.
    UnsupportedFormat(Format),
    Vips(libvips_rs::error::Error),
}

impl From<libvips_rs::error::Error> for ProcessError {
    fn from(e: libvips_rs::error::Error) -> Self {
        ProcessError::Vips(e)
    }
}

impl From<PlanError> for ProcessError {
    fn from(e: PlanError) -> Self {
        ProcessError::BadRequest(e.to_string())
    }
}

pub struct ImageProcessor {
    _app: VipsApp,
}

impl ImageProcessor {
    pub fn new() -> Self {
        Self {
            _app: VipsApp::new("iiif-processor", false).expect("Failed to init libvips"),
        }
    }

    fn load(path: &str, identifier: &str) -> Result<VipsImage, libvips_rs::error::Error> {
        if path.to_lowercase().ends_with(".pdf") {
            let page = identifier
                .split_once(":page:")
                .and_then(|(_, p)| p.parse().ok())
                .unwrap_or(0);
            pdf::load_pdf_page(path, page)
        } else {
            VipsImage::new_from_file(path)
        }
    }

    pub fn get_image_size(&self, path: &str, identifier: &str) -> Result<(i32, i32), libvips_rs::error::Error> {
        let img = Self::load(path, identifier)?;
        Ok((img.get_width(), img.get_height()))
    }

    pub fn process_image(&self, path: &str, req: &ImageRequest) -> Result<Vec<u8>, ProcessError> {
        let img = Self::load(path, &req.identifier)?;
        // The same plan the WASM client uses, so both produce identical geometry.
        let p: Plan = plan(req, img.get_width() as u32, img.get_height() as u32, Limits::default())?;

        // 1. Region
        let r = p.region;
        let img = if (r.x, r.y, r.w as i32, r.h as i32) == (0, 0, img.get_width(), img.get_height()) {
            img
        } else {
            ops::extract_area(&img, r.x as i32, r.y as i32, r.w as i32, r.h as i32)?
        };

        // 2. Size
        let img = if (p.width, p.height) == (r.w, r.h) {
            img
        } else {
            let hscale = p.width as f64 / r.w as f64;
            let vscale = p.height as f64 / r.h as f64;
            ops::resize_with_opts(&img, hscale, &ops::ResizeOptions { vscale, ..Default::default() })?
        };

        // 3. Rotation (mirror first, per spec)
        let img = if p.mirror { ops::flip(&img, ops::Direction::Horizontal)? } else { img };
        let img = if p.rotation == 0.0 {
            img
        } else if p.is_orthogonal_rotation() {
            let angle = match p.rotation as u32 {
                90 => ops::Angle::D90,
                180 => ops::Angle::D180,
                _ => ops::Angle::D270,
            };
            ops::rot(&img, angle)?
        } else {
            ops::rotate(&img, p.rotation)?
        };

        // 4. Quality
        let img = match p.quality {
            Quality::Default | Quality::Color => img,
            Quality::Gray => ops::colourspace(&img, ops::Interpretation::BW)?,
            Quality::Bitonal => {
                let gray = ops::colourspace(&img, ops::Interpretation::BW)?;
                let mut threshold = [128.0];
                ops::relational_const(&gray, ops::OperationRelational::More, &mut threshold)?
            }
        };

        // 5. Format
        let out = match p.format {
            Format::Jpg => ops::jpegsave_buffer_with_opts(
                &img,
                &ops::JpegsaveBufferOptions { q: 85, ..Default::default() },
            )?,
            Format::Png => ops::pngsave_buffer(&img)?,
            Format::Webp => ops::webpsave_buffer(&img)?,
            Format::Tif => ops::tiffsave_buffer(&img)?,
            Format::Gif => ops::gifsave_buffer(&img)?,
            Format::Pdf => return Err(ProcessError::UnsupportedFormat(Format::Pdf)),
        };
        Ok(out)
    }
}
