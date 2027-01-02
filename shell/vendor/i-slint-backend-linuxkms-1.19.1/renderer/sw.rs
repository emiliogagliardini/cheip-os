// Copyright © SixtyFPS GmbH <info@slint.dev>
// SPDX-License-Identifier: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0

//! Delegate the rendering to the [`i_slint_renderer_software::SoftwareRenderer`]

use i_slint_core::api::PhysicalSize as PhysicalWindowSize;
use i_slint_core::platform::PlatformError;
use i_slint_core::renderer::DrawOutcome;
pub use i_slint_renderer_software::SoftwareRenderer;
use i_slint_renderer_software::{PremultipliedRgbaColor, RepaintBufferType, TargetPixel};
use std::cell::RefCell;
use std::sync::Arc;

use crate::display::RenderingRotation;

pub struct SoftwareRendererAdapter {
    renderer: SoftwareRenderer,
    display: Arc<dyn crate::display::swdisplay::SoftwareBufferDisplay>,
    presenter: Arc<dyn crate::display::Presenter>,
    size: PhysicalWindowSize,
    shadow: Option<RefCell<Shadow>>,
}

/// Cheip OS: the picture drawn in ordinary memory, then copied to the display's
/// buffer. Blending reads the pixels under it, and a dumb buffer is slow to read
/// (write-combined). It also lets the display rotate three buffers, where the
/// renderer itself knows of two. With CHEIP_SW_SHADOW=1
#[derive(Default)]
struct Shadow {
    /// u32, so that every pixel format finds its alignment
    pixels: Vec<u32>,
    valid: bool,
    /// The areas changed by the last frames, the newest first
    history: std::collections::VecDeque<Vec<(i32, i32, i32, i32)>>,
}

/// The oldest buffer that is brought up to date with the changes alone
const SHADOW_HISTORY: usize = 3;

impl Shadow {
    fn frame_drawn(&mut self, damage: Vec<(i32, i32, i32, i32)>) {
        self.valid = true;
        self.history.push_front(damage);
        self.history.truncate(SHADOW_HISTORY);
    }

    /// Brings a buffer drawn `age` frames ago up to date (0: never drawn)
    fn copy_to(&self, target: &mut [u8], age: u8, pitch: usize, bytes_per_pixel: usize) {
        let source: &[u8] = bytemuck::cast_slice(&self.pixels);
        let source = &source[..target.len()];
        let age = age as usize;
        if age == 0 || age > self.history.len() || pitch == 0 {
            target.copy_from_slice(source);
            return;
        }
        let (columns, rows) = (pitch / bytes_per_pixel, target.len() / pitch);
        for (i, &(x, y, w, h)) in self.history.iter().take(age).flatten().enumerate() {
            // a scrolling list changes the same area in every frame
            if self.history.iter().take(age).flatten().take(i).any(|&(x2, y2, w2, h2)| {
                x2 <= x && y2 <= y && x2 + w2 >= x + w && y2 + h2 >= y + h
            }) {
                continue;
            }
            let clip = |v: i32, max: usize| (v.max(0) as usize).min(max);
            let (left, right) = (clip(x, columns) * bytes_per_pixel, clip(x + w, columns) * bytes_per_pixel);
            if left >= right {
                continue;
            }
            for row in clip(y, rows)..clip(y + h, rows) {
                let (from, to) = (row * pitch + left, row * pitch + right);
                target[from..to].copy_from_slice(&source[from..to]);
            }
        }
    }
}

const SOFTWARE_RENDER_SUPPORTED_DRM_FOURCC_FORMATS: &[drm::buffer::DrmFourcc] = &[
    // Preferred formats
    drm::buffer::DrmFourcc::Xrgb8888,
    drm::buffer::DrmFourcc::Argb8888,
    drm::buffer::DrmFourcc::Bgra8888,
    // drm::buffer::DrmFourcc::Rgba8888,

    // 16-bit formats
    drm::buffer::DrmFourcc::Rgb565,
    // drm::buffer::DrmFourcc::Bgr565,

    // // 4444 formats
    // drm::buffer::DrmFourcc::Argb4444,
    // drm::buffer::DrmFourcc::Abgr4444,
    // drm::buffer::DrmFourcc::Rgba4444,
    // drm::buffer::DrmFourcc::Bgra4444,

    // // Single channel formats
    // drm::buffer::DrmFourcc::Gray8,
    // drm::buffer::DrmFourcc::C8,
    // drm::buffer::DrmFourcc::R8,
    // drm::buffer::DrmFourcc::R16,

    // // Dual channel formats
    // drm::buffer::DrmFourcc::Gr88,
    // drm::buffer::DrmFourcc::Rg88,
    // drm::buffer::DrmFourcc::Gr1616,
    // drm::buffer::DrmFourcc::Rg1616,

    // // 10-bit formats
    // drm::buffer::DrmFourcc::Xrgb2101010,
    // drm::buffer::DrmFourcc::Argb2101010,
    // drm::buffer::DrmFourcc::Abgr2101010,
    // drm::buffer::DrmFourcc::Rgba1010102,
    // drm::buffer::DrmFourcc::Bgra1010102,
    // drm::buffer::DrmFourcc::Rgbx1010102,
    // drm::buffer::DrmFourcc::Bgrx1010102,
];

#[repr(transparent)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct DumbBufferPixelXrgb888(pub u32);

#[repr(transparent)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct DumbBufferPixelBgra8888(pub u32);

impl From<DumbBufferPixelXrgb888> for PremultipliedRgbaColor {
    #[inline]
    fn from(pixel: DumbBufferPixelXrgb888) -> Self {
        let v = pixel.0;
        PremultipliedRgbaColor {
            red: (v >> 16) as u8,
            green: (v >> 8) as u8,
            blue: v as u8,
            alpha: (v >> 24) as u8,
        }
    }
}

impl From<PremultipliedRgbaColor> for DumbBufferPixelXrgb888 {
    #[inline]
    fn from(pixel: PremultipliedRgbaColor) -> Self {
        Self(
            (pixel.alpha as u32) << 24
                | ((pixel.red as u32) << 16)
                | ((pixel.green as u32) << 8)
                | (pixel.blue as u32),
        )
    }
}

impl From<DumbBufferPixelBgra8888> for PremultipliedRgbaColor {
    #[inline]
    fn from(pixel: DumbBufferPixelBgra8888) -> Self {
        let v = pixel.0;
        PremultipliedRgbaColor {
            red: (v >> 8) as u8,
            green: (v >> 16) as u8,
            blue: (v >> 24) as u8,
            alpha: v as u8,
        }
    }
}

impl From<PremultipliedRgbaColor> for DumbBufferPixelBgra8888 {
    #[inline]
    fn from(pixel: PremultipliedRgbaColor) -> Self {
        Self(
            pixel.alpha as u32
                | ((pixel.red as u32) << 8)
                | ((pixel.green as u32) << 16)
                | ((pixel.blue as u32) << 24),
        )
    }
}

impl TargetPixel for DumbBufferPixelXrgb888 {
    fn blend(&mut self, color: PremultipliedRgbaColor) {
        let mut x = PremultipliedRgbaColor::from(*self);
        x.blend(color);
        *self = x.into();
    }

    fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self(0xff000000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }

    fn background() -> Self {
        Self(0)
    }
}

impl TargetPixel for DumbBufferPixelBgra8888 {
    fn blend(&mut self, color: PremultipliedRgbaColor) {
        let mut x = PremultipliedRgbaColor::from(*self);
        x.blend(color);
        *self = x.into();
    }
    fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self(0x000000ff | ((r as u32) << 8) | ((g as u32) << 16) | ((b as u32) << 24))
    }
    fn background() -> Self {
        Self(0)
    }
}

impl SoftwareRendererAdapter {
    #[allow(clippy::new_ret_no_self)]
    pub fn new(
        device_opener: &crate::DeviceOpener,
        _requested_graphics_api: Option<&i_slint_core::graphics::RequestedGraphicsAPI>,
    ) -> Result<Box<dyn crate::fullscreenwindowadapter::FullscreenRenderer>, PlatformError> {
        let display = crate::display::swdisplay::new(
            device_opener,
            SOFTWARE_RENDER_SUPPORTED_DRM_FOURCC_FORMATS,
        )?;

        let (width, height) = display.size();
        let size = i_slint_core::api::PhysicalSize::new(width, height);

        let shadow = (display.is_write_combined_memory()
            && crate::display::swdisplay::shadow_wanted())
        .then(Default::default);

        let renderer = Box::new(Self {
            renderer: SoftwareRenderer::new(),
            display: display.clone(),
            presenter: display.as_presenter(),
            size,
            shadow,
        });

        eprintln!(
            "Using Software renderer{}",
            if renderer.shadow.is_some() { ", drawing in ordinary memory" } else { "" }
        );

        Ok(renderer)
    }
}

impl crate::fullscreenwindowadapter::FullscreenRenderer for SoftwareRendererAdapter {
    fn as_core_renderer(&self) -> &dyn i_slint_core::renderer::Renderer {
        &self.renderer
    }

    fn render_and_present(
        &self,
        rotation: RenderingRotation,
    ) -> Result<DrawOutcome, PlatformError> {
        let _frame = super::frame_stats::Frame::start("software");
        self.display.map_back_buffer(&mut |pixels, age, format| {
            let mut shadow = self.shadow.as_ref().map(|s| s.borrow_mut());
            if let Some(s) = shadow.as_deref_mut()
                && s.pixels.len() != pixels.len().div_ceil(4)
            {
                *s = Shadow { pixels: vec![0; pixels.len().div_ceil(4)], ..Default::default() };
            }
            let drawn_age = match shadow.as_deref() {
                Some(s) => s.valid as u8,
                None => age,
            };
            self.renderer.set_repaint_buffer_type(match drawn_age {
                1 => RepaintBufferType::ReusedBuffer,
                2 => RepaintBufferType::SwappedBuffers,
                _ => RepaintBufferType::NewBuffer,
            });

            self.renderer.set_rendering_rotation(match rotation {
                RenderingRotation::NoRotation => {
                    i_slint_renderer_software::RenderingRotation::NoRotation
                }
                RenderingRotation::Rotate90 => {
                    i_slint_renderer_software::RenderingRotation::Rotate90
                }
                RenderingRotation::Rotate180 => {
                    i_slint_renderer_software::RenderingRotation::Rotate180
                }
                RenderingRotation::Rotate270 => {
                    i_slint_renderer_software::RenderingRotation::Rotate270
                }
            });

            let render = match format {
                drm::buffer::DrmFourcc::Xrgb8888 | drm::buffer::DrmFourcc::Argb8888 => {
                    render_to_pixels::<DumbBufferPixelXrgb888>
                }
                drm::buffer::DrmFourcc::Bgra8888 => render_to_pixels::<DumbBufferPixelBgra8888>,
                drm::buffer::DrmFourcc::Rgb565 => {
                    render_to_pixels::<i_slint_renderer_software::Rgb565Pixel>
                }
                _ => {
                    return Err(format!(
                        "Unsupported frame buffer format {format} used with software renderer"
                    )
                    .into());
                }
            };
            let damage = match shadow.as_deref_mut() {
                Some(s) => {
                    let len = pixels.len();
                    let drawn: &mut [u8] = bytemuck::cast_slice_mut(&mut s.pixels);
                    let damage = render(&self.renderer, &mut drawn[..len], self.size);
                    s.frame_drawn(damage.clone());
                    let pitch = len / (self.size.height as usize).max(1);
                    let bytes = if format == drm::buffer::DrmFourcc::Rgb565 { 2 } else { 4 };
                    s.copy_to(pixels, age, pitch, bytes);
                    damage
                }
                None => render(&self.renderer, pixels, self.size),
            };
            // Cheip OS: the software renderer's take_snapshot() renders with
            // the rotation left on the renderer into a buffer of the window
            // size. At 90° and 270° that fails its buffer size assertion (at
            // 180° the picture comes out upside down). Every frame sets the
            // rotation again before rendering, so leave the renderer upright
            // between frames and let a screenshot draw the window as it is.
            self.renderer
                .set_rendering_rotation(i_slint_renderer_software::RenderingRotation::NoRotation);
            self.display.set_damage(&damage);

            Ok(())
        })?;
        self.presenter.present()?;
        Ok(DrawOutcome::Success)
    }

    fn size(&self) -> i_slint_core::api::PhysicalSize {
        self.size
    }
}

/// Renders into the mapped frame buffer, reinterpreted as pixels of type `P`.
fn render_to_pixels<P: TargetPixel + bytemuck::Pod>(
    renderer: &SoftwareRenderer,
    pixels: &mut [u8],
    size: PhysicalWindowSize,
) -> Vec<(i32, i32, i32, i32)> {
    // The buffer's rows may be padded to the driver's pitch; the
    // stride in pixels comes from the mapping, not from the width.
    let height = (size.height as usize).max(1);
    let stride = (pixels.len() / height / std::mem::size_of::<P>()).max(size.width as usize);
    let buffer: &mut [P] = bytemuck::cast_slice_mut(pixels);
    let region = renderer.render(buffer, stride);
    region.iter().map(|(p, s)| (p.x, p.y, s.width as i32, s.height as i32)).collect()
}

#[cfg(test)]
mod tests;
