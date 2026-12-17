"""Transfer decoded RGBA pixels to the native raster compositor."""
from PIL import Image
from .storage_bridge import ROOT, invoke


def compose(dimensions, sources, patches):
    _, pixels = invoke('raster', ROOT, dimensions=dimensions,
                       sources=[image.size for image in sources], patches=patches,
                       content=b''.join(image.convert('RGBA').tobytes() for image in sources))
    return Image.frombytes('RGBA', tuple(dimensions), pixels)


def decode(content, *, metadata_only=False, particle=False):
    metadata, pixels = invoke('image_decode', ROOT, content=content, metadata_only=metadata_only, particle=particle)
    size = (metadata['width'], metadata['height'])
    return size if metadata_only else Image.frombytes('RGBA', size, pixels)


def open_image(path, *, metadata_only=False):
    with path.open('rb') as file:
        content = file.read(160_000_001)
    return decode(content, metadata_only=metadata_only)


def encode_png(image):
    _, pixels = invoke('image_encode', ROOT, dimensions=image.size,
                       content=image.convert('RGBA').tobytes())
    return pixels


def blend(destination, source, factors, tint=(255, 255, 255, 255)):
    if destination.size != source.size:
        raise ValueError('Blend image dimensions differ')
    _, pixels = invoke('blend', ROOT, dimensions=source.size, blend=factors, tint=tint,
                       content=destination.convert('RGBA').tobytes() + source.convert('RGBA').tobytes())
    return Image.frombytes('RGBA', source.size, pixels)


def resize(image, dimensions, *, cubic=False, thumbnail=False):
    metadata, pixels = invoke('resize', ROOT, source=image.size, dimensions=dimensions,
                       cubic=cubic, thumbnail=thumbnail, content=image.convert('RGBA').tobytes())
    return Image.frombytes('RGBA', (metadata['width'], metadata['height']), pixels)


def validate_image(content):
    metadata, _ = invoke('image_decode', ROOT, content=content, validate_only=True)
    return metadata


def affine(image, dimensions, coefficients, method):
    _, pixels = invoke('affine', ROOT, source=image.size, dimensions=dimensions,
                       coefficients=coefficients, method=int(method),
                       content=image.convert('RGBA').tobytes())
    return Image.frombytes('RGBA', dimensions, pixels)


def view_parameters(scale, camera, flip_uv_y=False, flip_screen_y=False, flip_uv_x=False):
    return {'scale': scale, 'camera': camera, 'flip_y': flip_uv_y,
            'flip_screen_y': flip_screen_y, 'flip_x': flip_uv_x}


def sprite_raster(image, viewport, matrix, pivot, view, method):
    metadata, pixels = invoke('sprite_raster', ROOT, source=image.size, viewport=viewport,
                              matrix=matrix, pivot=pivot, view=view, method=int(method), content=image.convert('RGBA').tobytes())
    if not pixels:
        return None
    return (Image.frombytes('RGBA', tuple(metadata['dimensions']), pixels),
            metadata['origin'], metadata['polygon'])
