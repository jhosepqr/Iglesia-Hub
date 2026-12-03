"""Convert the pinned RVR1909 MyBible snapshot to Iglesia Hub's bundled FSB."""
import argparse
import gzip
import hashlib
import json
import re
import sqlite3
import tempfile
from pathlib import Path

SOURCE_SHA256 = "8fc9d93e03c36d1a802bcaa2625edcf769d81f452356613570908fe6b27edc25"
STRONG = re.compile(r"<S>[0-9]+(?:(?:</S>)|(?=\s|$))")


def convert(source: Path, destination: Path) -> None:
    encoded = source.read_bytes()
    if hashlib.sha256(encoded).hexdigest() != SOURCE_SHA256:
        raise ValueError("RVR1909 source digest mismatch")
    with tempfile.TemporaryDirectory() as directory:
        db_path = Path(directory) / "bible.sqlite"
        db_path.write_bytes(gzip.decompress(encoded))
        with sqlite3.connect(f"{db_path.as_uri()}?mode=ro&immutable=1", uri=True) as db:
            books = {}
            for number, short, name in db.execute(
                "SELECT book_number, short_name, long_name FROM books ORDER BY book_number"
            ):
                book = {"name": name, "abbreviation": short, "chapters": {}}
                if " (" in name:
                    book["customName"] = name.split(" (", 1)[0]
                books[number] = book
            count = 0
            for book, chapter, verse, text in db.execute(
                "SELECT book_number, chapter, verse, text FROM verses "
                "ORDER BY book_number, chapter, verse"
            ):
                text = " ".join(STRONG.sub("", text).split())
                if not text or "<S>" in text or "</S>" in text:
                    raise ValueError(f"unexpected annotation in verse {book}:{chapter}:{verse}")
                chapters = books[book]["chapters"]
                item = chapters.setdefault(chapter, {"number": chapter, "verses": []})
                item["verses"].append({"number": verse, "text": text})
                count += 1
    if len(books) != 66 or count != 31102:
        raise ValueError("RVR1909 source is incomplete")
    for book in books.values():
        book["chapters"] = list(book["chapters"].values())
    bible = ["rvr1909", {"name": "Reina-Valera 1909", "books": list(books.values())}]
    fsb = json.dumps(bible, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    destination.write_bytes(gzip.compress(fsb, compresslevel=9, mtime=0))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("destination", type=Path)
    args = cli.parse_args()
    convert(args.source, args.destination)
