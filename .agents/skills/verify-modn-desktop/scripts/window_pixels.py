"""Pixels of one window, read through PrintWindow.

The capture works for an off-screen window and never changes the foreground.
"""

import ctypes
from ctypes import wintypes

from fixtures import require

PW_RENDERFULLCONTENT = 2


class _BitmapInfoHeader(ctypes.Structure):
    _fields_ = [
        ("biSize", wintypes.DWORD),
        ("biWidth", wintypes.LONG),
        ("biHeight", wintypes.LONG),
        ("biPlanes", wintypes.WORD),
        ("biBitCount", wintypes.WORD),
        ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD),
        ("biXPelsPerMeter", wintypes.LONG),
        ("biYPelsPerMeter", wintypes.LONG),
        ("biClrUsed", wintypes.DWORD),
        ("biClrImportant", wintypes.DWORD),
    ]


def _libraries():
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
    handle = ctypes.c_void_p
    signatures = [
        (user32.GetWindowRect, [handle, ctypes.POINTER(wintypes.RECT)], wintypes.BOOL),
        (user32.GetDC, [handle], handle),
        (user32.ReleaseDC, [handle, handle], ctypes.c_int),
        (user32.PrintWindow, [handle, handle, wintypes.UINT], wintypes.BOOL),
        (gdi32.CreateCompatibleDC, [handle], handle),
        (gdi32.CreateCompatibleBitmap, [handle, ctypes.c_int, ctypes.c_int], handle),
        (gdi32.SelectObject, [handle, handle], handle),
        (gdi32.DeleteObject, [handle], wintypes.BOOL),
        (gdi32.DeleteDC, [handle], wintypes.BOOL),
        (
            gdi32.GetDIBits,
            [handle, handle, wintypes.UINT, wintypes.UINT, handle, handle, wintypes.UINT],
            ctypes.c_int,
        ),
    ]
    for function, arguments, result in signatures:
        function.argtypes = arguments
        function.restype = result
    return user32, gdi32


def window_bgra(hwnd):
    """The window content as BGRA bytes, one row after the other."""
    user32, gdi32 = _libraries()
    rect = wintypes.RECT()
    require(user32.GetWindowRect(hwnd, ctypes.byref(rect)), "GetWindowRect failed")
    width, height = rect.right - rect.left, rect.bottom - rect.top
    screen = user32.GetDC(None)
    memory = gdi32.CreateCompatibleDC(screen)
    bitmap = gdi32.CreateCompatibleBitmap(screen, width, height)
    previous = gdi32.SelectObject(memory, bitmap)
    try:
        require(user32.PrintWindow(hwnd, memory, PW_RENDERFULLCONTENT), "PrintWindow failed")
        gdi32.SelectObject(memory, previous)
        header = _BitmapInfoHeader(
            biSize=ctypes.sizeof(_BitmapInfoHeader),
            biWidth=width,
            biHeight=-height,
            biPlanes=1,
            biBitCount=32,
        )
        pixels = ctypes.create_string_buffer(width * height * 4)
        rows = gdi32.GetDIBits(memory, bitmap, 0, height, pixels, ctypes.byref(header), 0)
        require(rows == height, f"GetDIBits read {rows} of {height} rows")
        return pixels.raw
    finally:
        gdi32.DeleteObject(bitmap)
        gdi32.DeleteDC(memory)
        user32.ReleaseDC(None, screen)


def count_color(hwnd, red, green, blue):
    """How many pixels of the window have exactly this colour."""
    pixels = window_bgra(hwnd)
    wanted = bytes((blue, green, red))
    return sum(
        pixels[index : index + 3] == wanted for index in range(0, len(pixels), 4)
    )
