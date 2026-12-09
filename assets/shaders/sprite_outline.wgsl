// Pixel-art silhouette outline.
//
// Drawn on a quad slightly larger than the target sprite. For every fragment that is
// transparent in the sprite, look at the sprite's alpha within `thickness` world
// units; if any opaque texel is that close, paint the outline colour. Everything else
// is fully transparent, so the real sprite stays untouched on top.

#import bevy_sprite::mesh2d_vertex_output::VertexOutput

// x, y = uv origin of the current atlas frame, z, w = its uv size.
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> frame_uv: vec4<f32>;
// x, y = sprite size in world units, z = outline thickness in world units.
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var<uniform> size_thickness: vec4<f32>;
// x, y = 1.0 when the sprite is flipped on that axis.
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> flip: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var<uniform> outline_color: vec4<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var sprite_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(5) var sprite_sampler: sampler;

// Sprite alpha at `local`, a position in world units from the sprite's top-left corner.
fn coverage(local: vec2<f32>) -> f32 {
    let size = size_thickness.xy;
    if any(local < vec2<f32>(0.0)) || any(local >= size) {
        return 0.0;
    }
    var f = local / size;
    if flip.x > 0.5 {
        f.x = 1.0 - f.x;
    }
    if flip.y > 0.5 {
        f.y = 1.0 - f.y;
    }
    let uv = frame_uv.xy + f * frame_uv.zw;
    return textureSampleLevel(sprite_texture, sprite_sampler, uv, 0.0).a;
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let thickness = size_thickness.z;
    let padded = size_thickness.xy + vec2<f32>(2.0 * thickness);
    let local = mesh.uv * padded - vec2<f32>(thickness);

    if coverage(local) > 0.5 {
        return vec4<f32>(0.0);
    }

    let radius = i32(thickness);
    let reach = radius * radius + 1;
    for (var dy = -radius; dy <= radius; dy++) {
        for (var dx = -radius; dx <= radius; dx++) {
            if dx * dx + dy * dy <= reach
                && coverage(local + vec2<f32>(f32(dx), f32(dy))) > 0.5 {
                return outline_color;
            }
        }
    }
    return vec4<f32>(0.0);
}
