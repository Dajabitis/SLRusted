"""Turns a 3D model into an `.obj` for the map editor's `mp objimport`, keeping its colours.

`.obj` materials only have one colour, so textures and vertex colours are sampled once per face and
become plain materials. Works for low-poly models; a detailed texture is averaged over each face.

Runs in Blender:

    blender -b --factory-startup --python-exit-code 1 --python tools/model-convert/convert.py -- \
        model.glb out.obj [--size METRES] [--faces COUNT] [--only NAME]

  --size   length of the longest side (default: as in the file)
  --faces  simplifies to about this many triangles
  --only   keeps the objects whose name contains this
"""

import argparse
import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

# Where a triangle is sampled: near its centre and halfway to each corner.
SAMPLES = ((1 / 3, 1 / 3, 1 / 3), (2 / 3, 1 / 6, 1 / 6), (1 / 6, 2 / 3, 1 / 6), (1 / 6, 1 / 6, 2 / 3))


def load(path: Path) -> None:
    kind = path.suffix.lower()
    if kind == ".blend":
        bpy.ops.wm.open_mainfile(filepath=str(path), use_scripts=False)
        return
    bpy.ops.wm.read_factory_settings(use_empty=True)
    importers = {
        ".glb": bpy.ops.import_scene.gltf,
        ".gltf": bpy.ops.import_scene.gltf,
        ".fbx": bpy.ops.import_scene.fbx,
        ".obj": bpy.ops.wm.obj_import,
        ".stl": bpy.ops.wm.stl_import,
        ".ply": bpy.ops.wm.ply_import,
    }
    if kind not in importers:
        raise SystemExit(f"unsupported format {kind}: use {', '.join(importers)} or .blend")
    importers[kind](filepath=str(path))


def to_linear(c: float) -> float:
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def upstream_image(socket):
    """The first image texture that feeds a shader input."""
    waiting, seen = [link.from_node for link in socket.links], set()
    while waiting:
        node = waiting.pop(0)
        if node in seen:
            continue
        seen.add(node)
        if node.type == "TEX_IMAGE" and node.image:
            return node.image
        waiting += [link.from_node for i in node.inputs for link in i.links]
    return None


class Surface:
    """A material's colour, plain or from its image."""

    images: dict = {}

    def __init__(self, material):
        self.color, self.alpha, self.image = (0.8, 0.8, 0.8), 1.0, None
        if material is None:
            return
        self.color = tuple(material.diffuse_color[:3])
        nodes = material.node_tree.nodes if material.node_tree else ()
        shader = next((n for n in nodes if n.type == "BSDF_PRINCIPLED"), None)
        if shader is None:
            return
        base = shader.inputs["Base Color"]
        self.color = tuple(base.default_value[:3])
        if not shader.inputs["Alpha"].is_linked:
            self.alpha = shader.inputs["Alpha"].default_value
        image = upstream_image(base)
        if image and image.size[0] and image.size[1]:
            if image.name not in self.images:
                srgb = image.colorspace_settings.name == "sRGB"
                self.images[image.name] = (*image.size, image.channels, image.pixels[:], srgb)
            self.image = self.images[image.name]

    def at(self, uv) -> tuple:
        if self.image is None or uv is None:
            return self.color
        width, height, channels, pixels, srgb = self.image
        x, y = int(uv[0] % 1.0 * width) % width, int(uv[1] % 1.0 * height) % height
        start = (y * width + x) * channels
        texel = [pixels[start + (i if channels >= 3 else 0)] for i in range(3)]
        return tuple(to_linear(c) for c in texel) if srgb else tuple(texel)


def paint(mesh) -> None:
    """Gives every face a plain material with its average colour."""
    surfaces = [Surface(m) for m in mesh.materials] or [Surface(None)]
    uvs = mesh.uv_layers.active
    shades = mesh.color_attributes.active_color if mesh.color_attributes else None
    mesh.calc_loop_triangles()
    totals: dict[int, list] = {}
    for triangle in mesh.loop_triangles:
        surface = surfaces[min(triangle.material_index, len(surfaces) - 1)]
        for weights in SAMPLES:
            uv = None
            if uvs:
                uv = sum((uvs.data[l].uv * w for l, w in zip(triangle.loops, weights)), Vector((0, 0)))
            color = surface.at(uv)
            if shades:
                points = triangle.loops if shades.domain == "CORNER" else triangle.vertices
                shade = [sum(shades.data[p].color[i] * w for p, w in zip(points, weights)) for i in range(3)]
                color = tuple(a * b for a, b in zip(color, shade))
            total = totals.setdefault(triangle.polygon_index, [0.0, 0.0, 0.0, 0.0, surface.alpha])
            for i in range(3):
                total[i] += color[i] * triangle.area
            total[3] += triangle.area
    slots: dict[tuple, int] = {}
    chosen = []
    for polygon in mesh.polygons:
        *rgb, weight, alpha = totals.get(polygon.index, [0.8, 0.8, 0.8, 1.0, 1.0])
        color = tuple(round(c / weight, 3) if weight else 0.8 for c in rgb) + (round(alpha, 2),)
        chosen.append(slots.setdefault(color, len(slots)))
    mesh.materials.clear()
    for color in slots:
        material = bpy.data.materials.new(f"Color{len(bpy.data.materials)}")
        material.use_nodes = True
        shader = next(n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
        shader.inputs["Base Color"].default_value = (*color[:3], 1.0)
        shader.inputs["Alpha"].default_value = color[3]
        material.diffuse_color = color
        mesh.materials.append(material)
    mesh.polygons.foreach_set("material_index", chosen)


def main() -> None:
    parser = argparse.ArgumentParser(prog="convert.py")
    parser.add_argument("model", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--size", type=float)
    parser.add_argument("--faces", type=int)
    parser.add_argument("--only")
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1:])

    load(args.model.resolve())
    graph = bpy.context.evaluated_depsgraph_get()
    parts = []
    for source in list(bpy.context.scene.objects):
        if source.type != "MESH" or source.hide_render:
            continue
        if args.only and args.only.lower() not in source.name.lower():
            continue
        # Modifiers and poses applied, in world space.
        evaluated = source.evaluated_get(graph)
        mesh = bpy.data.meshes.new_from_object(evaluated, preserve_all_data_layers=True, depsgraph=graph)
        mesh.transform(evaluated.matrix_world)
        if evaluated.matrix_world.determinant() < 0:
            mesh.flip_normals()
        paint(mesh)
        parts.append(bpy.data.objects.new(source.name, mesh))
    if not parts:
        raise SystemExit("no meshes to convert")
    scene = bpy.data.scenes.new("Converted")
    bpy.context.window.scene = scene
    for part in parts:
        scene.collection.objects.link(part)
        part.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    if len(parts) > 1:
        bpy.ops.object.join()
    result = bpy.context.view_layer.objects.active
    mesh = result.data

    # The pivot is under the middle of the model, on its lowest point.
    low = Vector([min(v.co[i] for v in mesh.vertices) for i in range(3)])
    high = Vector([max(v.co[i] for v in mesh.vertices) for i in range(3)])
    longest = max(high - low)
    pivot = Vector(((low.x + high.x) / 2, (low.y + high.y) / 2, low.z))
    scale = args.size / longest if args.size and longest else 1.0
    mesh.transform(Matrix.Scale(scale, 4) @ Matrix.Translation(-pivot))

    mesh.calc_loop_triangles()
    if args.faces and len(mesh.loop_triangles) > args.faces:
        weld = result.modifiers.new("Weld", "WELD")
        weld.merge_threshold = 1e-5
        simplify = result.modifiers.new("Decimate", "DECIMATE")
        simplify.ratio = args.faces / len(mesh.loop_triangles)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.wm.obj_export(
        filepath=str(args.output.resolve()), export_selected_objects=True, export_uv=False,
        export_normals=False,
    )
    size = (high - low) * scale
    print(f"{args.output}: {len(mesh.loop_triangles)} triangles before simplifying, "
          f"{len(mesh.materials)} colours, {size.x:.2f} x {size.y:.2f} x {size.z:.2f} m")


main()
