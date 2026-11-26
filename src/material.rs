//! Custom materials - shaders, uniforms.

use crate::{
    Error, FrogCx,
    quad_gl::{FrogGl, GlPipeline},
    texture::{FrogTextures, Texture2D},
    tobytes::ToBytes,
};
use miniquad::{PipelineParams, ShaderSource, UniformDesc};
use std::sync::Arc;

#[derive(PartialEq)]
struct GlPipelineGuarded(GlPipeline);

/// Material instance loaded on GPU.
#[derive(Clone, PartialEq)]
pub struct Material {
    pipeline: Arc<GlPipelineGuarded>,
}

impl std::fmt::Debug for Material {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Material").finish()
    }
}

impl Material {
    /// Set GPU uniform value for this material.
    /// "name" should be from "uniforms" list used for material creation.
    /// Otherwise uniform value would be silently ignored.
    pub fn set_uniform<T>(&self, gl: &mut FrogGl, name: &str, uniform: T) {
        gl.set_uniform(self.pipeline.0, name, uniform);
    }
    /// Set a uniform array for this material. See [`Self::set_uniform`].
    pub fn set_uniform_array<T: ToBytes>(&self, gl: &mut FrogGl, name: &str, uniform: &[T]) {
        gl.set_uniform_array(self.pipeline.0, name, uniform);
    }
    /// Set a texture for this material. See [`Self::set_uniform`].
    pub fn set_texture(
        &self,
        gl: &mut FrogGl,
        textures: &FrogTextures,
        name: &str,
        texture: Texture2D,
    ) {
        gl.set_texture(textures, self.pipeline.0, name, texture);
    }
}

/// Params used for material loading.
/// It is not possible to change material params at runtime, so this
/// struct is used only once - at "load_material".
#[derive(Default)]
pub struct MaterialParams {
    /// miniquad pipeline configuration for this material.
    /// Things like blending, culling, depth dest
    pub pipeline_params: PipelineParams,

    /// List of custom uniforms used in this material
    pub uniforms: Vec<UniformDesc>,

    /// List of textures used in this material
    pub textures: Vec<String>,
}

impl FrogCx {
    /// Creates custom material
    ///
    /// For OpenGL and Metal examples check examples/custom_material.rs.
    ///
    /// # Default variables for OpenGL backend:
    /// ## Attributes (order doesn't matter, any could be skipped):
    /// ```glsl
    /// attribute vec3 position;
    /// attribute vec4 color0;
    /// attribute vec2 texcoord;
    /// ```
    /// ## Uniforms (order doesn't matter, any could be skipped):
    /// ```glsl
    /// uniform mat4 Model;
    /// uniform mat4 Projection;
    /// uniform float4 _Time;
    /// ```
    /// ## Textures (order doesn't matter, any could be skipped):
    /// ```glsl
    /// uniform sampler2D Texture;
    /// uniform sampler2D _ScreenTexture; // check examples/screen_texture.rs to see how it works
    /// ```
    ///
    /// # Default variables for Metal backend:
    /// ## Attributes (order doesn't matter, any could be skipped, should have exact index in attribute()):
    /// ```msl
    /// struct Vertex
    /// {
    ///     float3 position    [[attribute(0)]];
    ///     float2 texcoord    [[attribute(1)]];
    ///     float4 color0      [[attribute(2)]];
    /// };
    /// ```
    /// ## Uniforms (**order matters, all fields before needed one should present**):
    /// **All uniforms are in the same buffer, so order matters also for custom additional uniforms**
    /// ```msl
    /// struct Uniforms
    /// {
    ///     float4x4 Model;
    ///     float4x4 Projection;
    ///     float4 _Time;
    ///     ...
    ///     additional uniforms
    /// };
    /// // same for vertexShader
    /// // Only buffer(0) is correct here
    /// fragment float4 fragmentShader(..., constant Uniforms& u [[buffer(0)]], ...) {...}
    /// ```
    /// ## Textures (order doesn't matter, any could be skipped, should have exact indices in `texture()` and `sampler()`):
    /// ```msl
    /// // same for vertexShader
    /// fragment float4 fragmentShader(...,
    ///     texture2d<float> Texture [[texture(0)]],
    ///     sampler TextureSmplr [[sampler(0)]],
    ///     _ScreenTexture is not working for metal for now
    ///     ...
    /// ) {...}
    /// ```
    ///
    pub fn load_material(
        &mut self,
        shader: ShaderSource,
        params: MaterialParams,
    ) -> Result<Material, Error> {
        let pipeline = self.gl.make_pipeline(
            &mut *self.backend,
            shader,
            params.pipeline_params,
            params.uniforms,
            params.textures,
        )?;

        Ok(Material {
            pipeline: Arc::new(GlPipelineGuarded(pipeline)),
        })
    }
}

impl FrogGl {
    /// All following frogquad rendering calls will use the given material.
    pub fn use_material(&mut self, material: &Material) {
        self.pipeline(Some(material.pipeline.0));
    }

    /// Use default frogquad material.
    pub fn use_default_material(&mut self) {
        self.pipeline(None);
    }
}

/// Shader related functionality
pub mod shaders {
    type IncludeFilename = String;
    type IncludeContent = String;

    /// Configuration for shared preprocessing
    #[derive(Debug, Clone, Default)]
    pub struct PreprocessorConfig {
        /// List of includes for the shader
        pub includes: Vec<(IncludeFilename, IncludeContent)>,
    }

    impl PreprocessorConfig {}

    /// Preprocess a shader
    pub fn preprocess_shader(source: &str, config: &PreprocessorConfig) -> String {
        let mut res = source.chars().collect::<Vec<_>>();

        fn find(data: &[char], n: &mut usize, target: &str) -> bool {
            if *n >= data.len() {
                return false;
            }
            let target = target.chars().collect::<Vec<_>>();

            'outer: for i in *n..data.len() {
                for j in 0..target.len() {
                    if data[i + j] != target[j] {
                        *n += 1;
                        continue 'outer;
                    }
                }
                return true;
            }
            false
        }

        fn skip_character(data: &[char], n: &mut usize, target: char) {
            while *n < data.len() && data[*n] == target {
                *n += 1;
            }
        }

        let mut i = 0;
        while find(&res, &mut i, "#include") {
            let directive_start_ix = i;
            i += "#include".len();
            skip_character(&res, &mut i, ' ');
            assert!(res[i] == '\"');
            i += 1;
            let filename_start_ix = i;
            find(&res, &mut i, "\"");
            let filename_end_ix = i;
            let filename = res[filename_start_ix..filename_end_ix]
                .iter()
                .cloned()
                .collect::<String>();

            let include_content = config
                .includes
                .iter()
                .find(|(name, _)| name == &filename)
                .unwrap_or_else(|| panic!("Include file {filename} in not on \"includes\" list"));

            let _ = res
                .splice(
                    directive_start_ix..filename_end_ix + 1,
                    include_content.1.chars(),
                )
                .collect::<Vec<_>>();
        }

        res.into_iter().collect()
    }

    #[test]
    fn preprocessor_test() {
        let shader_string = r#"
#version blah blah

asd
asd

#include "hello.glsl"

qwe
"#;

        let preprocessed = r#"
#version blah blah

asd
asd

iii
jjj

qwe
"#;

        let result = preprocess_shader(
            shader_string,
            &PreprocessorConfig {
                includes: vec![("hello.glsl".to_string(), "iii\njjj".to_string())],
            },
        );

        assert_eq!(result, preprocessed);
    }
}
