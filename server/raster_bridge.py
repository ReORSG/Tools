"""Transfer decoded RGBA pixels to the native raster compositor."""
from PIL import Image
from .storage_bridge import ROOT, invoke


def compose(dimensions, sources, patches):
    _, pixels = invoke('raster', ROOT, dimensions=dimensions,
                       sources=[image.size for image in sources], patches=patches,
                       content=b''.join(image.convert('RGBA').tobytes() for image in sources))
    return Image.frombytes('RGBA', tuple(dimensions), pixels)
