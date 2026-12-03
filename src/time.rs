//! Cross platform system time access and FPS counters.

use crate::FrogCx;

impl FrogCx {
    /// Draws the current FPS on the screen. For extra customization, please use `draw_text` instead.
    #[cfg(feature = "text")]
    pub fn draw_fps(&mut self) {
        let fps = self.fps();
        self.draw_text(format!("FPS: {fps}"), 0., 16., 32., crate::Color::WHITE);
    }

    /// Returns current FPS
    pub fn fps(&mut self) -> i32 {
        (1. / self.frame_time) as i32
    }

    /// Returns duration in seconds of the last frame drawn
    pub fn frame_time(&mut self) -> f32 {
        self.frame_time as f32
    }

    /// Returns elapsed wall-clock time in seconds since start
    ///
    /// Note that as real world time progresses during computation,
    /// the value returned will change. Therefore if you want
    /// your game logic update to happen at the same *in-game* time
    /// for all game objects, you should call this function once
    /// save the value and reuse it throughout your code.
    pub fn time(&mut self) -> f64 {
        miniquad::date::now() - self.start_time
    }
}
