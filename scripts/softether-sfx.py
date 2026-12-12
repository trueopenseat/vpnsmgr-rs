"""Unpacks the official SoftEther VPN Server Windows installer.

    python -I scripts/softether-sfx.py <installer.exe> <out dir>

The installer keeps each file as a PE resource of type DATAFILE (Cedar/SW.c,
SwSfxExtractProcess). A resource named raw_* is stored as is; any other is a
4-byte big-endian size followed by zlib data (Mayaqua UncompressBuf).
Needs pefile.
"""
import os
import struct
import sys
import zlib

import pefile


def main(src, out):
    pe = pefile.PE(src, fast_load=True)
    pe.parse_data_directories(
        directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_RESOURCE"]])
    image = pe.get_memory_mapped_image()
    os.makedirs(out, exist_ok=True)
    for t in pe.DIRECTORY_ENTRY_RESOURCE.entries:
        if str(t.name) != "DATAFILE":
            continue
        for e in t.directory.entries:
            name = str(e.name).lower()
            d = e.directory.entries[0].data.struct
            data = image[d.OffsetToData:d.OffsetToData + d.Size]
            if name.startswith("raw_"):
                name = name[4:]
            else:
                size = struct.unpack(">I", data[:4])[0]
                data = zlib.decompress(data[4:])
                if len(data) != size:
                    sys.exit(f"{name}: expected {size} bytes, got {len(data)}")
            if os.path.basename(name) != name or name.startswith("."):
                sys.exit(f"unexpected resource name {name!r}")
            with open(os.path.join(out, name), "wb") as f:
                f.write(data)
            print(name, len(data))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
