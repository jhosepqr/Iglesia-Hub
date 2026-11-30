"""Build the Windows x64 portable ZIP from existing release binaries."""

import argparse
from pathlib import Path
import re
import struct
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile

ROOT = Path(__file__).resolve().parents[2]
PREFIX = "Iglesia-Hub"
BINARIES = ("ih-ui.exe", "ih-cli.exe")


def check_binary(path: Path) -> None:
    with path.open("rb") as binary:
        header = binary.read(64)
        if len(header) != 64 or header[:2] != b"MZ":
            raise ValueError(f"{path} no es un ejecutable de Windows")
        binary.seek(struct.unpack_from("<I", header, 60)[0])
        header = binary.read(24)
        if len(header) != 24 or header[:4] != b"PE\0\0":
            raise ValueError(f"{path} tiene una cabecera PE inválida")
        machine, = struct.unpack_from("<H", header, 4)
        characteristics, = struct.unpack_from("<H", header, 22)
        if machine != 0x8664 or characteristics & 0x2002 != 0x0002:
            raise ValueError(f"{path} debe ser un ejecutable de Windows x64")


def package(bin_dir: Path, output: Path, revision: str) -> None:
    if not re.fullmatch(r"[a-fA-F0-9]{40}", revision):
        raise ValueError("la revisión debe ser un SHA completo de Git")
    if output.exists():
        raise FileExistsError(f"ya existe {output}")
    for binary in BINARIES:
        check_binary(bin_dir / binary)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        archive = Path(temp) / output.name
        with ZipFile(archive, "w", compression=ZIP_DEFLATED) as zip_file:
            for binary in BINARIES:
                zip_file.write(bin_dir / binary, f"{PREFIX}/{binary}")
            zip_file.write(ROOT / "LICENSE", f"{PREFIX}/LICENSE")
            zip_file.write(
                ROOT / "docs/rust-migration/WINDOWS-PORTABLE.md",
                f"{PREFIX}/LEEME.md",
            )
            zip_file.writestr(
                f"{PREFIX}/FUENTE.txt",
                f"https://github.com/jhosepqr/Iglesia-Hub/tree/{revision.lower()}\n"
                "Iglesia Hub deriva de FreeShow, de ChurchApps y sus colaboradores.\n"
                "https://github.com/ChurchApps/FreeShow\n",
            )
        # Archive and destination are on the same filesystem. A hard link
        # publishes the finished file exclusively and never overwrites it.
        output.hardlink_to(archive)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--revision", required=True)
    args = parser.parse_args()
    try:
        package(args.bin_dir, args.output, args.revision)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
