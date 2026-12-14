"""Generate derived PBR normal, roughness, and foliage alpha maps from photo albedos.

Run with system Python (requires Pillow and NumPy):
    python3 tools/blender/textures_pbr.py

Also importable from Blender Python scripts to create glTF-2.0-ready Principled BSDF
materials referencing assets/blender/textures/.
"""

from pathlib import Path
import numpy as np
from PIL import Image, ImageFilter

TEX_DIR = Path(__file__).resolve().parents[2] / "assets" / "blender" / "textures"

# (key, albedo_filename, normal_strength, rough_min, rough_max, export_albedo_size)
SURFACE_SPECS = [
    ("brick_aged", "brick_aged_albedo.jpg", 2.6, 0.72, 0.96, 768),
    ("plaster_peeling", "plaster_peeling_albedo.jpg", 1.8, 0.76, 0.96, 768),
    ("plaster_cafe_dusk", "plaster_cafe_dusk_albedo.jpg", 1.9, 0.74, 0.96, 768),
    ("sandstone_arcade", "sandstone_arcade_albedo.jpg", 2.2, 0.68, 0.92, 768),
    ("asphalt_worn", "asphalt_worn_albedo.jpg", 1.7, 0.78, 0.96, 768),
    ("sidewalk_stone", "sidewalk_stone_albedo.jpg", 2.0, 0.72, 0.94, 768),
    ("wood_dark_carved", "wood_dark_carved_albedo.jpg", 2.8, 0.50, 0.85, 768),
    ("wood_table_aged", "wood_table_aged_albedo.jpg", 1.8, 0.42, 0.78, 768),
    ("bark_banyan", "bark_banyan_albedo.jpg", 3.0, 0.78, 0.98, 768),
    ("metal_shutter", "metal_shutter_albedo.jpg", 2.4, 0.40, 0.78, 768),
    ("paper_news", "paper_news_albedo.jpg", 0.5, 0.82, 0.96, 512),
]


def _sobel_normal(gray: np.ndarray, strength: float) -> np.ndarray:
    """Compute tileable tangent-space normal map from luminance height field."""
    # Periodic wrap padding for seamless tiling
    g = np.pad(gray, 1, mode="wrap")
    dx = (
        -g[:-2, :-2] + g[:-2, 2:]
        - 2.0 * g[1:-1, :-2] + 2.0 * g[1:-1, 2:]
        - g[2:, :-2] + g[2:, 2:]
    ) * (strength / 8.0)
    dy = (
        -g[:-2, :-2] - 2.0 * g[:-2, 1:-1] - g[:-2, 2:]
        + g[2:, :-2] + 2.0 * g[2:, 1:-1] + g[2:, 2:]
    ) * (strength / 8.0)
    nx = -dx
    ny = dy  # OpenGL / glTF +Y up
    nz = np.ones_like(gray)
    length = np.sqrt(nx * nx + ny * ny + nz * nz) + 1e-8
    out = np.stack(
        [
            (nx / length * 0.5 + 0.5),
            (ny / length * 0.5 + 0.5),
            (nz / length * 0.5 + 0.5),
        ],
        axis=-1,
    )
    return np.clip(out * 255.0, 0, 255).astype(np.uint8)


def build_pbr_maps(tex_dir: Path = TEX_DIR) -> None:
    """Generate web-sized albedo, normal, roughness, and foliage alpha maps."""
    for key, src_name, n_strength, r_min, r_max, web_size in SURFACE_SPECS:
        src_path = tex_dir / src_name
        if not src_path.exists():
            raise FileNotFoundError(f"Missing photo texture: {src_path}")
        img = Image.open(src_path).convert("RGB")

        # Web-optimized albedo (preserves original crispness at sensible GLB weight)
        web_img = img.resize((web_size, web_size), Image.Resampling.LANCZOS)
        web_img.save(tex_dir / f"{key}_web.jpg", quality=82, optimize=True)

        # Height field at 512x512 for compact normal + roughness maps
        h_img = img.resize((512, 512), Image.Resampling.LANCZOS).convert("L")
        h_blur = h_img.filter(ImageFilter.GaussianBlur(radius=1.0))
        gray = np.asarray(h_img, dtype=np.float32) / 255.0
        gray_smooth = np.asarray(h_blur, dtype=np.float32) / 255.0
        height = 0.65 * gray + 0.35 * gray_smooth

        normal_rgb = _sobel_normal(height, n_strength)
        Image.fromarray(normal_rgb, mode="RGB").save(
            tex_dir / f"{key}_normal.jpg", quality=80, optimize=True
        )

        # Roughness: darker crevices rougher, highlights slightly smoother
        inv = 1.0 - height
        rough = r_min + (r_max - r_min) * np.clip(inv * 0.85 + 0.15, 0.0, 1.0)
        rough_u8 = np.clip(rough * 255.0, 0, 255).astype(np.uint8)
        Image.fromarray(rough_u8, mode="L").save(
            tex_dir / f"{key}_rough.jpg", quality=78, optimize=True
        )

    # Foliage alpha cutout from black-background studio photo
    foliage_raw = tex_dir / "foliage_banyan_raw.png"
    if foliage_raw.exists():
        f_img = Image.open(foliage_raw).convert("RGB").resize(
            (512, 512), Image.Resampling.LANCZOS
        )
        arr = np.asarray(f_img, dtype=np.float32)
        # Chroma + luminance key for pure black studio background
        lum = arr.max(axis=-1)
        green_bias = np.maximum(0.0, arr[:, :, 1] - 0.5 * arr[:, :, 2])
        signal = np.maximum(lum, green_bias * 1.4)
        alpha = np.clip((signal - 14.0) / 24.0, 0.0, 1.0)
        # Soft fringe boost to eliminate dark borders on leaf edges
        rgba = np.zeros((512, 512, 4), dtype=np.uint8)
        rgb = arr.copy()
        edge = (alpha > 0.05) & (alpha < 0.85)
        rgb[edge] = np.clip(rgb[edge] / np.maximum(alpha[edge, None], 0.35), 0, 255)
        # Warm golden-hour olive shift so canopy harmonizes with hero reference
        rgb[:, :, 0] = np.clip(rgb[:, :, 0] * 1.06, 0, 255)
        rgb[:, :, 1] = np.clip(rgb[:, :, 1] * 0.96, 0, 255)
        rgb[:, :, 2] = np.clip(rgb[:, :, 2] * 0.78, 0, 255)
        rgba[:, :, :3] = rgb.astype(np.uint8)
        rgba[:, :, 3] = np.clip(alpha * 255.0, 0, 255).astype(np.uint8)
        Image.fromarray(rgba, mode="RGBA").save(
            tex_dir / "foliage_banyan_rgba.png", optimize=True
        )
        # Also remove raw 1.9MB PNG after generating compact RGBA? Keep it out of git or keep compact.
        print("Built foliage_banyan_rgba.png")

    print(f"Built PBR maps for {len(SURFACE_SPECS)} surfaces in {tex_dir}")


if __name__ == "__main__":
    build_pbr_maps()
