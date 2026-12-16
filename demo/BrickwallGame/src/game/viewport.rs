//! Virtual 16:9 coordinate system and aspect-ratio letterboxing math.
//!
//! Pure geometry module decoupled from Macroquad so viewport calculations and
//! screen-to-virtual coordinate transforms can be tested headlessly.

use crate::game::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::physics::{Rect, Vec2};

/// Canonical 16:9 aspect ratio for the virtual canvas.
pub const VIRTUAL_ASPECT_RATIO: f32 = VIRTUAL_WIDTH / VIRTUAL_HEIGHT;

/// Aspect-preserving projection of a fixed virtual canvas into an arbitrary window size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VirtualViewport {
    pub virtual_width: f32,
    pub virtual_height: f32,
    pub window_width: f32,
    pub window_height: f32,
    /// Uniform scale factor from virtual units to logical window pixels.
    pub scale: f32,
    /// Centered destination rectangle of the virtual canvas in logical window coordinates.
    pub destination: Rect,
}

impl VirtualViewport {
    /// Fits the canonical 1280x720 (16:9) virtual canvas into the given logical window size.
    pub fn fit(window_width: f32, window_height: f32) -> Self {
        Self::fit_size(VIRTUAL_WIDTH, VIRTUAL_HEIGHT, window_width, window_height)
    }

    /// Fits an arbitrary virtual canvas size into the given logical window size while
    /// preserving aspect ratio and centering the canvas (letterboxing or pillarboxing).
    pub fn fit_size(
        virtual_width: f32,
        virtual_height: f32,
        window_width: f32,
        window_height: f32,
    ) -> Self {
        if !virtual_width.is_finite()
            || !virtual_height.is_finite()
            || !window_width.is_finite()
            || !window_height.is_finite()
            || virtual_width <= 0.0
            || virtual_height <= 0.0
            || window_width <= 0.0
            || window_height <= 0.0
        {
            return Self {
                virtual_width: virtual_width.max(0.0),
                virtual_height: virtual_height.max(0.0),
                window_width: window_width.max(0.0),
                window_height: window_height.max(0.0),
                scale: 0.0,
                destination: Rect::default(),
            };
        }

        let scale_x = window_width / virtual_width;
        let scale_y = window_height / virtual_height;
        let scale = scale_x.min(scale_y);

        let dest_w = virtual_width * scale;
        let dest_h = virtual_height * scale;
        let offset_x = (window_width - dest_w) * 0.5;
        let offset_y = (window_height - dest_h) * 0.5;

        Self {
            virtual_width,
            virtual_height,
            window_width,
            window_height,
            scale,
            destination: Rect::new(offset_x, offset_y, dest_w, dest_h),
        }
    }

    /// Returns `true` when the viewport has positive window dimensions and scale.
    pub fn is_valid(&self) -> bool {
        self.scale > 0.0
            && self.window_width > 0.0
            && self.window_height > 0.0
            && self.virtual_width > 0.0
            && self.virtual_height > 0.0
    }

    /// Converts a logical window/screen coordinate into virtual canvas coordinates.
    ///
    /// Returns `None` if the viewport is degenerate (e.g. minimized window).
    /// Points inside letterbox/pillarbox margins map smoothly outside `[0, virtual_size]`.
    pub fn screen_to_virtual(&self, screen_pos: Vec2) -> Option<Vec2> {
        if !self.is_valid() {
            return None;
        }
        Some(Vec2::new(
            (screen_pos.x - self.destination.x) / self.scale,
            (screen_pos.y - self.destination.y) / self.scale,
        ))
    }

    /// Converts a logical window/screen coordinate into virtual coordinates clamped to
    /// the virtual canvas bounds `[0..virtual_width, 0..virtual_height]`.
    pub fn screen_to_virtual_clamped(&self, screen_pos: Vec2) -> Option<Vec2> {
        self.screen_to_virtual(screen_pos).map(|pos| {
            Vec2::new(
                pos.x.clamp(0.0, self.virtual_width),
                pos.y.clamp(0.0, self.virtual_height),
            )
        })
    }

    /// Converts a virtual canvas coordinate into logical window/screen coordinates.
    pub fn virtual_to_screen(&self, virtual_pos: Vec2) -> Vec2 {
        Vec2::new(
            self.destination.x + virtual_pos.x * self.scale,
            self.destination.y + virtual_pos.y * self.scale,
        )
    }

    /// Returns `true` if a logical window point lies inside the active 16:9 canvas area.
    pub fn contains_screen_point(&self, screen_pos: Vec2) -> bool {
        self.is_valid()
            && screen_pos.x >= self.destination.left()
            && screen_pos.x <= self.destination.right()
            && screen_pos.y >= self.destination.top()
            && screen_pos.y <= self.destination.bottom()
    }

    /// Returns the four letterbox/pillarbox margin rectangles (left, right, top, bottom)
    /// in logical window coordinates. Margins with zero width or height are inactive.
    pub fn letterbox_bars(&self) -> [Rect; 4] {
        if !self.is_valid() {
            return [Rect::default(); 4];
        }

        let left_w = self.destination.left().max(0.0);
        let right_x = self.destination.right();
        let right_w = (self.window_width - right_x).max(0.0);

        let top_h = self.destination.top().max(0.0);
        let bottom_y = self.destination.bottom();
        let bottom_h = (self.window_height - bottom_y).max(0.0);

        [
            Rect::new(0.0, 0.0, left_w, self.window_height),
            Rect::new(right_x, 0.0, right_w, self.window_height),
            Rect::new(0.0, 0.0, self.window_width, top_h),
            Rect::new(0.0, bottom_y, self.window_width, bottom_h),
        ]
    }
}
