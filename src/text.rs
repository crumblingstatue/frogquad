//! Functions to load fonts and draw text.

use std::collections::HashMap;

use crate::{
    Error, FrogCx,
    color::Color,
    glam::vec3,
    math::Rect,
    texture::{FrogTextures, Image, TextureHandle},
};

use glam::vec2;
use miniquad::RenderingBackend;

use std::sync::{Arc, Mutex};

use crate::atlas::{Atlas, SpriteKey};

#[derive(Debug, Clone)]
pub(crate) struct CharacterInfo {
    pub offset_x: i32,
    pub offset_y: i32,
    pub advance: f32,
    pub sprite: SpriteKey,
}

/// TTF font loaded to GPU
#[derive(Clone)]
pub struct Font {
    font: Arc<fontdue::Font>,
    atlas: Arc<Mutex<Atlas>>,
    characters: Arc<Mutex<HashMap<(char, u16), CharacterInfo>>>,
}

/// World space dimensions of the text, measured by "measure_text" function
#[derive(Debug, Default, Clone, Copy)]
pub struct TextDimensions {
    /// Distance from very left to very right of the rasterized text
    pub width: f32,
    /// Distance from the bottom to the top of the text.
    pub height: f32,
    /// Height offset from the baseline of the text.
    /// "draw_text(.., X, Y, ..)" will be rendered in a "Rect::new(X, Y - dimensions.offset_y, dimensions.width, dimensions.height)"
    /// For reference check "text_measures" example.
    pub offset_y: f32,
}

impl std::fmt::Debug for Font {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Font")
            .field("font", &"fontdue::Font")
            .finish()
    }
}

impl Font {
    pub(crate) fn load_from_bytes(atlas: Arc<Mutex<Atlas>>, bytes: &[u8]) -> Result<Font, Error> {
        Ok(Font {
            font: Arc::new(fontdue::Font::from_bytes(
                bytes,
                fontdue::FontSettings::default(),
            )?),
            characters: Arc::new(Mutex::new(HashMap::new())),
            atlas,
        })
    }

    pub(crate) fn cache_glyph(&self, character: char, size: u16) {
        if self.contains(character, size) {
            return;
        }

        let (metrics, bitmap) = self.font.rasterize(character, size as f32);

        let (width, height) = (metrics.width as u16, metrics.height as u16);

        let sprite = self.atlas.lock().unwrap().new_unique_id();
        self.atlas.lock().unwrap().cache_sprite(
            sprite,
            Image {
                bytes: bitmap
                    .iter()
                    .flat_map(|coverage| [255, 255, 255, *coverage])
                    .collect(),
                width,
                height,
            },
        );
        let advance = metrics.advance_width;

        let (offset_x, offset_y) = (metrics.xmin, metrics.ymin);

        let character_info = CharacterInfo {
            advance,
            offset_x,
            offset_y,
            sprite,
        };

        self.characters
            .lock()
            .unwrap()
            .insert((character, size), character_info);
    }

    /// Returns whether the character has been cached
    pub(crate) fn contains(&self, character: char, size: u16) -> bool {
        self.characters
            .lock()
            .unwrap()
            .contains_key(&(character, size))
    }

    pub(crate) fn measure_text_ex(
        &self,
        text: impl AsRef<str>,
        font_size: u16,
        font_scale_x: f32,
        font_scale_y: f32,
        mut glyph_callback: impl FnMut(f32),
    ) -> TextDimensions {
        let text = text.as_ref();

        let dpi_scaling = miniquad::window::dpi_scale();
        let font_size = (font_size as f32 * dpi_scaling).ceil() as u16;

        let mut width = 0.0;
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;

        for character in text.chars() {
            if !self.contains(character, font_size) {
                self.cache_glyph(character, font_size);
            }

            let font_data = &self.characters.lock().unwrap()[&(character, font_size)];
            let offset_y = font_data.offset_y as f32 * font_scale_y;

            let atlas = self.atlas.lock().unwrap();
            let glyph = atlas.get(font_data.sprite).unwrap().rect;
            let advance = font_data.advance * font_scale_x;
            glyph_callback(advance);
            width += advance;
            min_y = min_y.min(offset_y);
            max_y = max_y.max(glyph.h * font_scale_y + offset_y);
        }

        TextDimensions {
            width: width / dpi_scaling,
            height: (max_y - min_y) / dpi_scaling,
            offset_y: max_y / dpi_scaling,
        }
    }
}

impl Font {
    /// List of ascii characters, may be helpful in combination with "populate_font_cache"
    pub fn ascii_character_list() -> Vec<char> {
        (0..255).filter_map(::std::char::from_u32).collect()
    }

    /// List of latin characters
    pub fn latin_character_list() -> Vec<char> {
        "qwertyuiopasdfghjklzxcvbnmQWERTYUIOPASDFGHJKLZXCVBNM1234567890!@#$%^&*(){}[].,:"
            .chars()
            .collect()
    }

    pub(crate) fn populate_font_cache(&self, characters: &[char], size: u16) {
        for character in characters {
            self.cache_glyph(*character, size);
        }
    }

    /// Sets the [FilterMode](https://docs.rs/miniquad/latest/miniquad/graphics/enum.FilterMode.html#) of this font's texture atlas.
    ///
    /// Use Nearest if you need integer-ratio scaling for pixel art, for example.
    ///
    /// # Example
    /// ```no_run
    ///
    /// # let fc: &mut frogquad::FrogCx = unimplemented!();
    /// let mut font = fc.get_default_font();
    /// font.set_filter(miniquad::FilterMode::Linear, &mut *fc.backend);
    /// ```
    pub fn set_filter(
        &mut self,
        filter_mode: miniquad::FilterMode,
        rend: &mut dyn RenderingBackend,
    ) {
        self.atlas.lock().unwrap().set_filter(filter_mode, rend);
    }
}

/// Arguments for "draw_text_ex" function such as font, font_size etc
#[derive(Debug, Clone)]
pub struct TextParams<'a> {
    /// The font to use. If `None`, the default font will be used.
    pub font: Option<&'a Font>,
    /// Base size for character height. The size in pixel used during font rasterizing.
    pub font_size: u16,
    /// The glyphs sizes actually drawn on the screen will be font_size * font_scale
    /// However with font_scale too different from 1.0 letters may be blurry
    pub font_scale: f32,
    /// Font X axis would be scaled by font_scale * font_scale_aspect
    /// and Y axis would be scaled by font_scale
    /// Default is 1.0
    pub font_scale_aspect: f32,
    /// Text rotation in radian
    /// Default is 0.0
    pub rotation: f32,
    /// Color of the text
    pub color: Color,
}

impl<'a> Default for TextParams<'a> {
    fn default() -> TextParams<'a> {
        TextParams {
            font: None,
            font_size: 20,
            font_scale: 1.0,
            font_scale_aspect: 1.0,
            color: Color::WHITE,
            rotation: 0.0,
        }
    }
}

impl FrogCx {
    /// Load font from file with "path"
    pub async fn load_ttf_font(&mut self, path: &str) -> Result<Font, Error> {
        let bytes = crate::file::load_file(self, path)
            .await
            .map_err(|_| Error::FontError("The Font file couldn't be loaded"))?;

        self.load_ttf_font_from_bytes(&bytes[..])
    }

    /// Load font from bytes array, may be use in combination with include_bytes!
    /// ```ignore
    /// let font = load_ttf_font_from_bytes(fc, include_bytes!("font.ttf"));
    /// ```
    pub fn load_ttf_font_from_bytes(&mut self, bytes: &[u8]) -> Result<Font, Error> {
        let atlas = Arc::new(Mutex::new(Atlas::new(
            &mut *self.backend,
            &self.textures,
            miniquad::FilterMode::Linear,
        )));

        let mut font = Font::load_from_bytes(atlas, bytes)?;

        font.populate_font_cache(&Font::ascii_character_list(), 15);

        font.set_filter(self.default_filter_mode, &mut *self.backend);

        Ok(font)
    }

    /// Draw text with given font_size
    /// Returns text size
    pub fn draw_text(
        &mut self,
        text: impl AsRef<str>,
        x: f32,
        y: f32,
        font_size: f32,
        color: Color,
    ) -> TextDimensions {
        self.draw_text_ex(
            text,
            x,
            y,
            TextParams {
                font_size: font_size as u16,
                font_scale: 1.0,
                color,
                ..Default::default()
            },
        )
    }

    /// Draw text with custom params such as font, font size and font scale
    /// Returns text size
    pub fn draw_text_ex(
        &mut self,
        text: impl AsRef<str>,
        x: f32,
        y: f32,
        params: TextParams,
    ) -> TextDimensions {
        let text = text.as_ref();

        if text.is_empty() {
            return TextDimensions::default();
        }

        let font = match params.font {
            Some(font) => font,
            None => &self.fonts_storage.default_font.clone(),
        };

        let dpi_scaling = miniquad::window::dpi_scale();

        let rot = params.rotation;
        let font_scale_x = params.font_scale * params.font_scale_aspect;
        let font_scale_y = params.font_scale;
        let font_size = (params.font_size as f32 * dpi_scaling).ceil() as u16;
        let font_size_f32 = font_size as f32;

        let mut total_width = 0.0;
        let mut max_offset_y = f32::MIN;
        let mut min_offset_y = f32::MAX;

        let mut last_character = None;

        for character in text.chars() {
            if !font.contains(character, font_size) {
                font.cache_glyph(character, font_size);
            }

            let kerning_offset = last_character
                .and_then(|left| font.font.horizontal_kern(left, character, font_size_f32))
                .unwrap_or(0.0);
            last_character = Some(character);

            let char_data = &font.characters.lock().unwrap()[&(character, font_size)];
            let offset_x = char_data.offset_x as f32 * font_scale_x;
            let offset_y = char_data.offset_y as f32 * font_scale_y;

            let mut atlas = font.atlas.lock().unwrap();
            let glyph = atlas.get(char_data.sprite).unwrap().rect;
            let glyph_scaled_h = glyph.h * font_scale_y;

            min_offset_y = min_offset_y.min(offset_y);
            max_offset_y = max_offset_y.max(glyph_scaled_h + offset_y);

            let rot_cos = rot.cos();
            let rot_sin = rot.sin();
            let dest_x = (offset_x + total_width) * rot_cos + (glyph_scaled_h + offset_y) * rot_sin;
            let dest_y =
                (offset_x + total_width) * rot_sin + (-glyph_scaled_h - offset_y) * rot_cos;

            // Kerning shifts along the text-flow direction. At `rot = 0`
            // text flows along +X, so the offset goes into dest.x; at
            // 90° / 270° text flows along ±Y, so it needs to go into
            // dest.y instead. Multiplying by (rot_cos, rot_sin) routes
            // the offset into the correct axis for any rotation.
            let kerning_logical = kerning_offset / dpi_scaling;
            let dest = Rect::new(
                dest_x / dpi_scaling + x + kerning_logical * rot_cos,
                dest_y / dpi_scaling + y + kerning_logical * rot_sin,
                glyph.w / dpi_scaling * font_scale_x,
                glyph.h / dpi_scaling * font_scale_y,
            );

            total_width += char_data.advance * font_scale_x + kerning_offset;
            let texture_id = atlas.texture(&mut *self.backend);

            self.draw_texture_ex(
                &crate::texture::Texture2D {
                    texture: TextureHandle::Unmanaged(texture_id),
                },
                dest.x,
                dest.y,
                params.color,
                crate::texture::DrawTextureParams {
                    dest_size: Some(vec2(dest.w, dest.h)),
                    source: Some(glyph),
                    rotation: rot,
                    pivot: Some(vec2(dest.x, dest.y)),
                    ..Default::default()
                },
            );
        }

        TextDimensions {
            width: total_width / dpi_scaling,
            height: (max_offset_y - min_offset_y) / dpi_scaling,
            offset_y: max_offset_y / dpi_scaling,
        }
    }

    /// Draw multiline text with the given font_size, line_distance_factor and color.
    /// If no line distance but a custom font is given, the fonts line gap will be used as line distance factor if it exists.
    pub fn draw_multiline_text(
        &mut self,
        text: impl AsRef<str>,
        x: f32,
        y: f32,
        font_size: f32,
        line_distance_factor: Option<f32>,
        color: Color,
    ) -> TextDimensions {
        self.draw_multiline_text_ex(
            text,
            x,
            y,
            line_distance_factor,
            TextParams {
                font_size: font_size as u16,
                font_scale: 1.0,
                color,
                ..Default::default()
            },
        )
    }

    /// Draw multiline text with the given line distance and custom params such as font, font size and font scale.
    /// If no line distance but a custom font is given, the fonts newline size will be used as line distance factor if it exists, else default to font size.
    pub fn draw_multiline_text_ex(
        &mut self,
        text: impl AsRef<str>,
        mut x: f32,
        mut y: f32,
        line_distance_factor: Option<f32>,
        params: TextParams,
    ) -> TextDimensions {
        let line_distance = match line_distance_factor {
            Some(distance) => distance,
            None => {
                let mut font_line_distance = 0.0;
                let font = if let Some(font) = params.font {
                    font
                } else {
                    &self.get_default_font()
                };
                if let Some(metrics) = font.font.horizontal_line_metrics(1.0) {
                    font_line_distance = metrics.new_line_size;
                }

                font_line_distance
            }
        };

        let mut dimensions = TextDimensions::default();
        let y_step = line_distance * params.font_size as f32 * params.font_scale;

        for line in text.as_ref().lines() {
            let line_dimensions = self.draw_text_ex(line, x, y, params.clone());
            x -= (line_distance * params.font_size as f32 * params.font_scale)
                * params.rotation.sin();
            y += (line_distance * params.font_size as f32 * params.font_scale)
                * params.rotation.cos();

            dimensions.width = f32::max(dimensions.width, line_dimensions.width);
            dimensions.height += y_step;

            if dimensions.offset_y == 0.0 {
                dimensions.offset_y = line_dimensions.offset_y;
            }
        }

        dimensions
    }
    /// Returns frogquads default font.
    pub fn get_default_font(&mut self) -> Font {
        self.fonts_storage.default_font.clone()
    }

    /// Replaces frogquads default font with `font`.
    pub fn set_default_font(&mut self, font: Font) {
        self.fonts_storage.default_font = font;
    }

    /// From given font size in world space gives
    /// (font_size, font_scale and font_aspect) params to make rasterized font
    /// looks good in currently active camera
    pub fn camera_font_scale(&mut self, world_font_size: f32) -> (u16, f32, f32) {
        let (scr_w, scr_h) = miniquad::window::screen_size();
        let cam_space = self
            .projection_matrix()
            .inverse()
            .transform_vector3(vec3(2., 2., 0.));
        let (cam_w, cam_h) = (cam_space.x.abs(), cam_space.y.abs());

        let screen_font_size = world_font_size * scr_h / cam_h;

        let font_size = screen_font_size as u16;

        (font_size, cam_h / scr_h, scr_h / scr_w * cam_w / cam_h)
    }
    /// Get the currently set default font
    pub fn default_font(&self) -> &Font {
        &self.fonts_storage.default_font
    }
}

impl Font {
    /// Get the text center.
    pub fn get_text_center(
        &self,
        text: impl AsRef<str>,
        font_size: u16,
        font_scale: f32,
        rotation: f32,
    ) -> crate::Vec2 {
        let measure = self.measure_text(text, font_size, font_scale);

        let x_center = measure.width / 2.0 * rotation.cos() + measure.height / 2.0 * rotation.sin();
        let y_center = measure.width / 2.0 * rotation.sin() - measure.height / 2.0 * rotation.cos();

        crate::Vec2::new(x_center, y_center)
    }
    /// Measure the dimensions of a piece of text
    pub fn measure_text(
        &self,
        text: impl AsRef<str>,
        font_size: u16,
        font_scale: f32,
    ) -> TextDimensions {
        self.measure_text_ex(text, font_size, font_scale, font_scale, |_| {})
    }
    /// Measure the dimensions of a piece of multiline text
    pub fn measure_multiline_text(
        &self,
        text: &str,
        font_size: u16,
        font_scale: f32,
        line_distance_factor: Option<f32>,
    ) -> TextDimensions {
        let line_distance = match line_distance_factor {
            Some(distance) => distance,
            None => match self.font.horizontal_line_metrics(1.0) {
                Some(metrics) => metrics.new_line_size,
                None => 1.0,
            },
        };

        let mut dimensions = TextDimensions::default();
        let y_step = line_distance * font_size as f32 * font_scale;

        for line in text.lines() {
            let line_dimensions =
                self.measure_text_ex(line, font_size, font_scale, font_scale, |_| {});

            dimensions.width = f32::max(dimensions.width, line_dimensions.width);
            dimensions.height += y_step;
            if dimensions.offset_y == 0.0 {
                dimensions.offset_y = line_dimensions.offset_y;
            }
        }

        dimensions
    }

    /// Converts word breaks to newlines wherever the text would otherwise exceed the given length.
    pub fn wrap_text(
        &self,
        text: &str,
        font_size: u16,
        font_scale: f32,
        maximum_line_length: f32,
    ) -> String {
        // This is always a bit too much memory, but it saves a lot of reallocations.
        let mut new_text =
            String::with_capacity(text.len() + text.chars().filter(|c| c.is_whitespace()).count());

        let mut current_word_start = 0usize;
        let mut current_word_end = 0usize;
        let mut characters = text.char_indices();
        let mut total_width = 0.0;
        let mut word_width = 0.0;

        self.measure_text_ex(text, font_size, font_scale, font_scale, |mut width| {
            // It's impossible this is called more often than the text has characters.
            let (idx, c) = characters.next().unwrap();
            let mut keep_char = true;

            if c.is_whitespace() {
                new_text.push_str(&text[current_word_start..idx + c.len_utf8()]);
                current_word_start = idx + c.len_utf8();
                word_width = 0.0;
                keep_char = false;

                // If we would wrap, ignore the whitespace.
                if total_width + width > maximum_line_length {
                    width = 0.0;
                }
            }

            // If a single word expands past the length limit, just break it up.
            if word_width + width > maximum_line_length {
                new_text.push_str(&text[current_word_start..current_word_end]);
                new_text.push('\n');
                current_word_start = current_word_end;
                total_width = 0.0;
                word_width = 0.0;
            }

            current_word_end = idx + c.len_utf8();
            if keep_char {
                word_width += width;
            }

            if c == '\n' {
                total_width = 0.0;
                word_width = 0.0;
                return;
            }

            total_width += width;

            if total_width > maximum_line_length {
                new_text.push('\n');
                total_width = word_width;
            }
        });

        new_text.push_str(&text[current_word_start..current_word_end]);

        new_text
    }
}

pub(crate) struct FontsStorage {
    pub(crate) default_font: Font,
}

impl FontsStorage {
    pub(crate) fn new(
        rend: &mut dyn miniquad::RenderingBackend,
        tex_ctx: &FrogTextures,
    ) -> FontsStorage {
        let atlas = Arc::new(Mutex::new(Atlas::new(
            rend,
            tex_ctx,
            miniquad::FilterMode::Linear,
        )));

        let default_font = Font::load_from_bytes(atlas, include_bytes!("ProggyClean.ttf")).unwrap();
        FontsStorage { default_font }
    }
}
