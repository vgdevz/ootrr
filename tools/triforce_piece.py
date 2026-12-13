"""Turns the Triforce piece art (Blender FBX export plus its PNG maps) into what the build uses.

    py -I tools/triforce_piece.py mesh <Triforce_Piece.fbx>
        Writes randomizer/core/src/triforce_look/mesh.rs: the points, faces and face UVs of the
        mesh, as the FBX stores them (the build turns, scales and centres them).

    py -I tools/triforce_piece.py raw <folder with the PNG maps> <out folder>
        Decodes each map to <out>/<Alb|Nrm|Rgh|Mtl|AO>.raw (u32 width, u32 height, u32 channels,
        then the 8 bit pixels, rows from the top). The ignored test
        `triforce_look::art::tests::make_payloads` encodes them into the game's texture formats.

Standard library only (the FBX and PNG files are zlib inside).
"""

import os
import struct
import sys
import zlib

MAPS = {
    "Alb": "Material.001_Base_color.png",
    "Nrm": "Material.001_Normal_DirectX.png",
    "Rgh": "Material.001_Specular_roughness.png",
    "Mtl": "Material.001_Base_metalness.png",
    "AO": "Material.001_Mixed_AO.png",
}
HERE = os.path.dirname(os.path.abspath(__file__))
MESH_RS = os.path.join(HERE, "..", "randomizer", "core", "src", "triforce_look", "mesh.rs")


def fbx_nodes(path):
    b = open(path, "rb").read()
    if not b.startswith(b"Kaydara FBX Binary"):
        raise SystemExit(path + " is not a binary FBX")
    big = struct.unpack_from("<I", b, 23)[0] >= 7500

    def node(o):
        if big:
            end, count, _ = struct.unpack_from("<QQQ", b, o)
            o += 24
        else:
            end, count, _ = struct.unpack_from("<III", b, o)
            o += 12
        n = b[o]
        o += 1
        if end == 0:
            return None, o
        name = b[o:o + n].decode("ascii", "replace")
        o += n
        props = []
        for _ in range(count):
            t = chr(b[o])
            o += 1
            if t in "YCIFDL":
                f = {"Y": "<h", "C": "<?", "I": "<i", "F": "<f", "D": "<d", "L": "<q"}[t]
                props.append(struct.unpack_from(f, b, o)[0])
                o += struct.calcsize(f)
            elif t in "fdlib":
                n, enc, size = struct.unpack_from("<III", b, o)
                o += 12
                raw = b[o:o + size]
                o += size
                if enc == 1:
                    raw = zlib.decompress(raw)
                f = {"f": "f", "d": "d", "l": "q", "i": "i", "b": "?"}[t]
                props.append(list(struct.unpack("<%d%s" % (n, f), raw)))
            elif t in "SR":
                n = struct.unpack_from("<I", b, o)[0]
                o += 4
                props.append(b[o:o + n] if t == "R" else b[o:o + n].decode("utf8", "replace"))
                o += n
            else:
                raise SystemExit("unknown FBX property type " + t)
        kids = []
        while o < end:
            k, o = node(o)
            if k is None:
                break
            kids.append(k)
        return {"name": name, "props": props, "kids": kids}, end

    o = 27
    top = []
    while True:
        n, o = node(o)
        if n is None:
            return top
        top.append(n)


def kid(n, name):
    for k in n["kids"]:
        if k["name"] == name:
            return k
    raise SystemExit("the FBX has no " + name)


def mesh(path):
    top = fbx_nodes(path)
    objects = [n for n in top if n["name"] == "Objects"][0]
    geos = [n for n in objects["kids"] if n["name"] == "Geometry"]
    if len(geos) != 1:
        raise SystemExit("expected one mesh in the FBX, found %d" % len(geos))
    g = geos[0]
    pts = kid(g, "Vertices")["props"][0]
    idx = kid(g, "PolygonVertexIndex")["props"][0]
    uv_layer = kid(g, "LayerElementUV")
    if kid(uv_layer, "MappingInformationType")["props"][0] != "ByPolygonVertex":
        raise SystemExit("the UVs are not stored per face corner")
    uvs = kid(uv_layer, "UV")["props"][0]
    uv_idx = kid(uv_layer, "UVIndex")["props"][0]
    faces, cur = [], []
    for i, x in enumerate(idx):
        cur.append((~x if x < 0 else x, uv_idx[i]))
        if x < 0:
            faces.append(cur)
            cur = []
    out = ["//! The Triforce piece mesh, written by `tools/triforce_piece.py mesh` from the artist's FBX.",
           "//! Points are as the FBX stores them; each face lists its corners as (point, U, V), with V",
           "//! counted up from the bottom of the maps as Blender does. Do not edit by hand.",
           "",
           "pub const POINTS: [[f64; 3]; %d] = [" % (len(pts) // 3)]
    for i in range(0, len(pts), 3):
        out.append("    [%r, %r, %r]," % tuple(round(v, 6) for v in pts[i:i + 3]))
    out.append("];")
    out.append("")
    out.append("pub const FACES: [&[(usize, f64, f64)]; %d] = [" % len(faces))
    for f in faces:
        out.append("    &[%s]," % ", ".join("(%d, %r, %r)" % (p, round(uvs[2 * u], 6), round(uvs[2 * u + 1], 6)) for p, u in f))
    out.append("];")
    with open(MESH_RS, "w", newline="\n") as fh:
        fh.write("\n".join(out) + "\n")
    print("wrote %s: %d points, %d faces" % (os.path.normpath(MESH_RS), len(pts) // 3, len(faces)))


def png(path):
    b = open(path, "rb").read()
    if b[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(path + " is not a PNG")
    o, data, w, h, ct = 8, b"", 0, 0, 0
    while o < len(b):
        n = struct.unpack(">I", b[o:o + 4])[0]
        t, d = b[o + 4:o + 8], b[o + 8:o + 8 + n]
        o += 12 + n
        if t == b"IHDR":
            w, h, depth, ct, _, _, lace = struct.unpack(">IIBBBBB", d)
            if depth != 8 or lace != 0 or ct not in (0, 2, 4, 6):
                raise SystemExit(path + ": only 8 bit, not interlaced, no palette")
        elif t == b"IDAT":
            data += d
    ch = {0: 1, 2: 3, 4: 2, 6: 4}[ct]
    raw = zlib.decompress(data)
    st = w * ch
    out = bytearray(h * st)
    prev = bytearray(st)
    o = 0
    for y in range(h):
        f = raw[o]
        line = bytearray(raw[o + 1:o + 1 + st])
        o += 1 + st
        if f == 1:
            for i in range(ch, st):
                line[i] = (line[i] + line[i - ch]) & 255
        elif f == 2:
            for i in range(st):
                line[i] = (line[i] + prev[i]) & 255
        elif f == 3:
            for i in range(st):
                line[i] = (line[i] + ((line[i - ch] if i >= ch else 0) + prev[i]) // 2) & 255
        elif f == 4:
            for i in range(st):
                a = line[i - ch] if i >= ch else 0
                c = prev[i - ch] if i >= ch else 0
                p = a + prev[i] - c
                pa, pb, pc = abs(p - a), abs(p - prev[i]), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else (prev[i] if pb <= pc else c))) & 255
        elif f != 0:
            raise SystemExit(path + ": bad PNG row filter")
        out[y * st:(y + 1) * st] = line
        prev = line
    return w, h, ch, bytes(out)


def raw(folder, out):
    os.makedirs(out, exist_ok=True)
    for key, name in MAPS.items():
        w, h, ch, px = png(os.path.join(folder, name))
        with open(os.path.join(out, key + ".raw"), "wb") as fh:
            fh.write(struct.pack("<III", w, h, ch) + px)
        print("%s: %dx%d, %d channel(s)" % (key, w, h, ch))


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "mesh":
        mesh(sys.argv[2])
    elif len(sys.argv) == 4 and sys.argv[1] == "raw":
        raw(sys.argv[2], sys.argv[3])
    else:
        raise SystemExit(__doc__)
