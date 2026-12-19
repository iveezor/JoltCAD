"""Small, bounded RGB PNG reader and review strips. No external codecs."""

from dataclasses import dataclass
import struct
import zlib

from .values import Error, count, items, require, unpack

SIGNATURE = b"\x89PNG\r\n\x1a\n"
MAX_PIXELS = 2_097_152


def chunk(name, data):
    return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))


@dataclass(frozen=True)
class RGB:
    w: int
    h: int
    data: bytes

    def png(self):
        row = self.w * 3
        scan = b"".join(b"\0" + self.data[i : i + row] for i in range(0, len(self.data), row))
        return (
            SIGNATURE
            + chunk(b"IHDR", struct.pack(">IIBBBBB", self.w, self.h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(scan, 5))
            + chunk(b"IEND", b"")
        )

    def crop(self, rect):
        x, y, w, h = items(rect, 4, 4, "crop x y width height")
        count(x, 0, self.w - 1)
        count(y, 0, self.h - 1)
        count(w, 1, self.w - x)
        count(h, 1, self.h - y)
        require(w * h <= 524288, "crop exceeds 524288 pixels", "limit")
        return RGB(
            w, h, b"".join(self.data[i : i + w * 3] for i in ((j * self.w + x) * 3 for j in range(y, y + h)))
        )

    def small(self, limit=320):
        if max(self.w, self.h) <= limit:
            return self
        scale = limit / max(self.w, self.h)
        w, h = max(1, round(self.w * scale)), max(1, round(self.h * scale))
        out = bytearray()
        for y in range(h):
            row = (2 * y + 1) * self.h // (2 * h) * self.w
            for x in range(w):
                i = (row + (2 * x + 1) * self.w // (2 * w)) * 3
                out.extend(self.data[i : i + 3])
        return RGB(w, h, bytes(out))

    def highlight(self, mask):
        require(len(mask) == self.w * self.h, "selection mask size mismatch")
        src = self.data
        out = bytearray(len(src))
        for i, selected in enumerate(mask):
            k = i * 3
            r, g, b = src[k], src[k + 1], src[k + 2]
            if selected:
                out[k] = (510 + r) // 3
                out[k + 1] = (142 + g) // 3
                out[k + 2] = (306 + b) // 3
            else:
                v = (r + g + b) // 6
                out[k] = v
                out[k + 1] = v
                out[k + 2] = v
        return RGB(self.w, self.h, bytes(out))


def decode(data):
    require(
        data.startswith(SIGNATURE) and len(data) <= 8 << 20,
        "expected an RGB or grayscale PNG up to 8 MiB",
        "png",
    )
    pos, compressed, channels = 8, bytearray(), None
    while pos + 12 <= len(data):
        n, tag = struct.unpack_from(">I4s", data, pos)
        require(n <= len(data) - pos - 12, "truncated PNG", "png")
        raw = data[pos + 8 : pos + 8 + n]
        checksum = struct.unpack_from(">I", data, pos + 8 + n)[0]
        require(zlib.crc32(tag + raw) == checksum, "PNG checksum mismatch", "png")
        pos += n + 12
        if tag == b"IHDR":
            require(pos == 33 and n == 13, "expected one IHDR", "png")
            w, h, bits, kind, comp, filt, interlace = struct.unpack(">IIBBBBB", raw)
            require(
                1 <= w <= 4096
                and 1 <= h <= 4096
                and w * h <= MAX_PIXELS
                and bits == 8
                and kind in (0, 2)
                and comp == filt == interlace == 0,
                "expected non-interlaced 8-bit RGB or grayscale PNG up to 2 MP",
                "png",
            )
            channels = 3 if kind == 2 else 1
        elif tag == b"IDAT" and channels:
            compressed += raw
        elif tag == b"IEND":
            require(not n and pos == len(data) and compressed, "bad PNG end", "png")
            break
        elif tag == b"tRNS" or not tag[0] & 32:
            raise Error("png", "unsupported PNG chunk or transparency")
    else:
        raise Error("png", "truncated PNG")
    stride = w * channels
    size = (stride + 1) * h
    scan = unpack(compressed, size)
    require(len(scan) == size, "wrong PNG payload length", "png")
    result = bytearray()
    prev = bytes(stride)
    for offset in range(0, size, stride + 1):
        method = scan[offset]
        require(method <= 4, "bad PNG filter", "png")
        row = bytearray(scan[offset + 1 : offset + stride + 1])
        if method:
            for i, code in enumerate(row):
                a = row[i - channels] if i >= channels else 0
                b = prev[i]
                if method == 4:
                    c = prev[i - channels] if i >= channels else 0
                    pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                    predictor = a if pa <= pb and pa <= pc else b if pb <= pc else c
                else:
                    predictor = a if method == 1 else b if method == 2 else (a + b) // 2
                row[i] = (code + predictor) & 255
        result.extend(row)
        prev = row
    if channels == 1:
        out = bytearray(w * h * 3)
        out[0::3] = out[1::3] = out[2::3] = result
        result = out
    return RGB(w, h, bytes(result))


def strip(images):
    require(len({image.h for image in images}) == 1, "review strip height mismatch")
    data = b"".join(im.data[y * im.w * 3 : (y + 1) * im.w * 3] for y in range(images[0].h) for im in images)
    return RGB(sum(i.w for i in images), images[0].h, data)


def delta(a, b, threshold=8, region=None, paint=False):
    require((a.w, a.h) == (b.w, b.h), "fixed views must have the same dimensions", "view")
    w, h = a.w, a.h
    if region is not None:
        require(len(region) == w * h, "region mask size mismatch")
    ad, bd = a.data, b.data
    data = bytearray(len(ad)) if paint else None
    if ad == bd:
        return {"pixels": 0, "mean_rgb": 0.0}, RGB(w, h, bytes(data)) if paint else None
    pixels, error = 0, 0
    xmin, xmax, ymin, ymax = w, 0, h, 0
    for j in range(w * h):
        if region is not None and not region[j]:
            continue
        i = j * 3
        r = ad[i] - bd[i]
        if r < 0:
            r = -r
        g = ad[i + 1] - bd[i + 1]
        if g < 0:
            g = -g
        blue = ad[i + 2] - bd[i + 2]
        if blue < 0:
            blue = -blue
        error += r + g + blue
        if paint:
            data[i] = 255 if r > 63 else r << 2
            data[i + 1] = 255 if g > 63 else g << 2
            data[i + 2] = 255 if blue > 63 else blue << 2
        if r > threshold or g > threshold or blue > threshold:
            pixels += 1
            x, y = j % w, j // w
            if x < xmin:
                xmin = x
            if x > xmax:
                xmax = x
            if y < ymin:
                ymin = y
            if y > ymax:
                ymax = y
    area = w * h if region is None else sum(region)
    result = {"pixels": pixels, "mean_rgb": round(error / max(1, 3 * area), 6)}
    if pixels:
        result["crop"] = [xmin, ymin, xmax - xmin + 1, ymax - ymin + 1]
    return result, RGB(w, h, bytes(data)) if paint else None
