from pathlib import Path
import math
import struct
import zlib

SIZES = (16, 24, 32, 48, 64, 128, 256)
SUPERSAMPLE = 4
PNG_FILTER_NONE = 0


def hex_rgb(value: str) -> tuple[float, float, float]:
    digits = value.lstrip("#")
    return tuple(float(int(digits[i : i + 2], 16)) for i in (0, 2, 4))


PRIMARY = hex_rgb("#1f6f5c")
PRIMARY_DEEP = hex_rgb("#185848")
ON_PRIMARY = hex_rgb("#ffffff")


def clamp(value: float, low: float = 0.0, high: float = 1.0) -> float:
    return low if value < low else high if value > high else value


def smoothstep(edge0: float, edge1: float, x: float) -> float:
    t = clamp((x - edge0) / (edge1 - edge0))
    return t * t * (3.0 - 2.0 * t)


def rounded_box_sdf(x: float, y: float, half_size: float, radius: float) -> float:
    dx = abs(x - 0.5) - (half_size - radius)
    dy = abs(y - 0.5) - (half_size - radius)
    ox = max(dx, 0.0)
    oy = max(dy, 0.0)
    outside = math.hypot(ox, oy)
    inside = min(max(dx, dy), 0.0)
    return outside + inside - radius


def segment_distance(
    px: float, py: float, ax: float, ay: float, bx: float, by: float
) -> float:
    vx = bx - ax
    vy = by - ay
    wx = px - ax
    wy = py - ay
    denom = vx * vx + vy * vy
    t = clamp((wx * vx + wy * vy) / denom) if denom > 0.0 else 0.0
    return math.hypot(px - (ax + t * vx), py - (ay + t * vy))


def in_monogram(x: float, y: float) -> bool:
    top, bottom = 0.25, 0.75
    if y < top or y > bottom:
        return False
    if 0.24 <= x <= 0.345 or 0.655 <= x <= 0.76:
        return True
    half_stroke = 0.052
    left_diag = segment_distance(x, y, 0.29, 0.285, 0.50, 0.565)
    right_diag = segment_distance(x, y, 0.71, 0.285, 0.50, 0.565)
    return min(left_diag, right_diag) <= half_stroke


def sample_pixel(x: float, y: float) -> tuple[float, float, float, float]:
    sdf = rounded_box_sdf(x, y, half_size=0.45, radius=0.16)
    if sdf > 0.0:
        return (0.0, 0.0, 0.0, 0.0)

    grad = smoothstep(0.15, 0.85, y)
    rim = 1.0 - smoothstep(-0.045, -0.008, sdf)
    depth = clamp(grad * 0.45 + rim * 0.55)
    r = PRIMARY[0] * (1.0 - depth) + PRIMARY_DEEP[0] * depth
    g = PRIMARY[1] * (1.0 - depth) + PRIMARY_DEEP[1] * depth
    b = PRIMARY[2] * (1.0 - depth) + PRIMARY_DEEP[2] * depth

    if in_monogram(x, y):
        return (ON_PRIMARY[0], ON_PRIMARY[1], ON_PRIMARY[2], 1.0)
    return (r, g, b, 1.0)


def render_png(size: int) -> bytes:
    scale = SUPERSAMPLE
    inv = 1.0 / (size * scale)
    samples_per_pixel = scale * scale
    raw = bytearray()

    for py in range(size):
        raw.append(PNG_FILTER_NONE)
        for px in range(size):
            sr = sg = sb = sa = 0.0
            for sy in range(scale):
                y = (py * scale + sy + 0.5) * inv
                for sx in range(scale):
                    x = (px * scale + sx + 0.5) * inv
                    r, g, b, a = sample_pixel(x, y)
                    sr += r * a
                    sg += g * a
                    sb += b * a
                    sa += a
            alpha = sa / samples_per_pixel
            if sa > 0.0:
                raw.extend((
                    int(round(clamp(sr / sa, 0.0, 255.0))),
                    int(round(clamp(sg / sa, 0.0, 255.0))),
                    int(round(clamp(sb / sa, 0.0, 255.0))),
                    int(round(clamp(alpha * 255.0, 0.0, 255.0))),
                ))
            else:
                raw.extend((0, 0, 0, 0))

    def chunk(tag: bytes, payload: bytes) -> bytes:
        body = tag + payload
        return (
            struct.pack(">I", len(payload))
            + body
            + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)
        )

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


def build_ico(sizes: tuple[int, ...] = SIZES) -> bytes:
    frames = [(size, render_png(size)) for size in sizes]
    header = struct.pack("<HHH", 0, 1, len(frames))
    directory = bytearray()
    offset = 6 + 16 * len(frames)
    for size, png in frames:
        dim = 0 if size == 256 else size
        directory.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(png), offset))
        offset += len(png)
    return header + bytes(directory) + b"".join(png for _, png in frames)


def main() -> None:
    target = Path(__file__).resolve().with_name("icon.ico")
    data = build_ico()
    target.write_bytes(data)
    print(f"Wrote {target} ({len(data)} bytes, {len(SIZES)} resolutions: {list(SIZES)})")
    png = render_png(max(SIZES))
    target.with_suffix(".png").write_bytes(png)
    print(f"Wrote {target.with_suffix('.png')} ({len(png)} bytes)")


if __name__ == "__main__":
    main()
