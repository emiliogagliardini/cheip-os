// Copyright © SixtyFPS GmbH <info@slint.dev>
// SPDX-License-Identifier: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0

// cSpell: ignore dumbbuffer
use std::sync::Arc;

use i_slint_core::platform::PlatformError;

pub trait SoftwareBufferDisplay {
    fn size(&self) -> (u32, u32);
    /// Calls the callback with exactly `pitch * height` bytes, including row padding
    /// but excluding any allocation padding after the last row.
    fn map_back_buffer(
        &self,
        callback: &mut dyn FnMut(
            &'_ mut [u8],
            u8,
            drm::buffer::DrmFourcc,
        ) -> Result<(), PlatformError>,
    ) -> Result<(), PlatformError>;
    /// Returns true if the buffer handed out by `map_back_buffer` is in
    /// write-combined or otherwise uncached memory, where CPU reads are an
    /// order of magnitude slower than reads from regular (cached) memory.
    /// Renderers that read back destination pixels should then render into a
    /// regular buffer and copy the result into the mapped buffer.
    fn is_write_combined_memory(&self) -> bool;
    /// Cheip OS: the size in bytes and the format of every buffer
    fn buffer_shape(&self) -> (usize, drm::buffer::DrmFourcc) {
        (0, drm::buffer::DrmFourcc::Xrgb8888)
    }
    /// Cheip OS: the buffer presented next and its age, when one is always off the
    /// screen (three of them) and may be filled from another thread
    fn free_buffer(&self) -> Option<(MappedBuffer, u8)> {
        None
    }
    fn as_presenter(self: Arc<Self>) -> Arc<dyn super::Presenter>;
    /// Cheip OS: the areas the renderer changed in the last frame (x, y, w, h),
    /// so the display only copies those
    fn set_damage(&self, _rects: &[(i32, i32, i32, i32)]) {}
}

/// Cheip OS: draw in ordinary memory and copy to the screen's buffers, which
/// are then three (with SLINT_DRM_FLIP=1). CHEIP_SW_SHADOW=1, or 2 to keep two
pub(crate) fn shadow_wanted() -> bool {
    std::env::var("CHEIP_SW_SHADOW").is_ok_and(|v| v == "1" || v == "2")
}

fn triple_wanted() -> bool {
    std::env::var("CHEIP_SW_SHADOW").is_ok_and(|v| v == "1") && std::env::var_os("SLINT_DRM_FLIP").is_some()
}

/// A screen buffer mapped for as long as the program runs
#[derive(Clone, Copy)]
pub struct MappedBuffer {
    start: *mut u8,
    len: usize,
}

// SAFETY: plain shared memory; who writes to it and when is up to `bytes`
unsafe impl Send for MappedBuffer {}

impl MappedBuffer {
    pub(crate) fn new(bytes: &'static mut [u8]) -> Self {
        Self { start: bytes.as_mut_ptr(), len: bytes.len() }
    }

    /// # Safety
    /// Nothing else may use the buffer, the screen included, while the slice lives.
    pub(crate) unsafe fn bytes(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.start, self.len) }
    }
}

mod dumbbuffer;
mod linuxfb;

pub fn negotiate_format(
    renderer_formats: &[drm::buffer::DrmFourcc],
    display_formats: &[drm::buffer::DrmFourcc],
) -> Option<drm::buffer::DrmFourcc> {
    renderer_formats
        .iter()
        .find(|&&renderer_format| display_formats.contains(&renderer_format))
        .copied()
}

pub fn new(
    device_opener: &crate::DeviceOpener,
    renderer_formats: &[drm::buffer::DrmFourcc],
) -> Result<Arc<dyn SoftwareBufferDisplay>, PlatformError> {
    if std::env::var_os("SLINT_BACKEND_LINUXFB").is_some() {
        return linuxfb::LinuxFBDisplay::new(device_opener, renderer_formats);
    }
    dumbbuffer::DumbBufferDisplay::new(device_opener, renderer_formats).or_else(
        |dumb_buffer_error| {
            linuxfb::LinuxFBDisplay::new(device_opener, renderer_formats).map_err(
                |linuxfb_error| {
                    PlatformError::Other(format!(
                        "Could not initialize software display.\nError using DRM dumb buffers: {dumb_buffer_error}\nError using legacy framebuffer: {linuxfb_error}"
                    ))
                },
            )
        },
    )
}
