"""Record the MIME choices of the pinned clients without consulting live services."""

import asyncio
import io
import json
import mimetypes
import os
from pathlib import Path
import sys
import tempfile
from unittest.mock import patch


def builtin_types():
    # A new instance contains only the interpreter defaults. The first
    # extension for a media type depends on the original insertion order.
    db = mimetypes.MimeTypes()
    return dict(
        types=db.types_map[True],
        common=db.types_map[False],
        compressed=list(db.encodings_map),
        suffixes=db.suffix_map,
        files=mimetypes.knownfiles,
    )


async def record():
    def offline(event, _args):
        if event in ("socket.getaddrinfo", "socket.connect"):
            raise PermissionError("the MIME comparison uses only in-memory responses")

    sys.addaudithook(offline)
    sys.path.insert(0, str(Path(__file__).resolve().parent / "hermes"))
    from gateway.relay import media
    from httpx._multipart import FileField
    from telegram import InputFile

    files = [
        "talk.wav", "note.opus", "track.m4a", "archive.tar.gz", "file.TGZ", "photo.SVGZ",
        "backup.tar.GZ", "report.txt.br", "book.txz", "copy.taz", "old.tbz2",
        "code.TS", "script.js", "meta.yml", "notes.log", "blob.gz", "sample.midi",
        "movie.mkv", "note.unknown", "app.apk", "empty.", ".txt", "..jpg", "a..jpg",
        "a/.hidden.jpg", "file.abc", "image.jpeg", "📁.PDF", "raw.txt?x=1",
        "https://files.test/image.png?s=1", "notes.MD", "sample.pict", "video.m4v",
        "data:text/csv;charset=utf-8,a,b", "data:,hello", "data:abc",
    ]
    downloads = [
        (None, mime) for mime in (
            "audio/wav", "audio/x-wav", "AUDIO/MPEG", "audio/mp4", "audio/ogg",
            "audio/webm", "image/jpeg", "VIDEO/MP4", "video/mpeg", "video/quicktime",
            "text/xml", "text/markdown", "text/plain; charset=UTF-8", "TEXT/PLAIN",
            "text/plain ; charset=utf-8", "application/zip", "application/octet-stream",
            "application/json", "application/pdf", "image/*", "*/*", "application/x-made-up", "",
        )
    ] + [
        (name, "image/jpeg") for name in (
            "report.PDF", ".hidden", "..hidden", "...abc", "a..svg", "noext",
            "a.a-b", "pic.é", "x.0123456789abcde", "x.0123456789abcdef",
        )
    ]
    # Replacing the file list keeps these expectations portable across hosts.
    # The file maps a type twice, assigns a new type to .wav, and has a comment.
    table = ("audio/x-wav wav\naudio/ogg opus\ntext/vnd.trolltech.linguist ts\n"
             "application/x-example abc def # ignored\ntext/example def\n")
    db = mimetypes.MimeTypes()
    db.readfp(io.StringIO(table))
    result = dict(table=table, uploads=[], downloads=[])
    relay = media.RelayMediaClient("http://127.0.0.1", "synthetic", "fixture")
    with patch.object(mimetypes, "_db", db):
        for name in [*files, "other.def", "x.ignored"]:
            result["uploads"].append(dict(
                name=name, mime=mimetypes.guess_type(name)[0],
                httpx=FileField("file", (name, b"x")).headers["Content-Type"],
                telegram=InputFile(b"x", filename=name).mimetype,
            ))
        for name, mime in [*downloads, (None, "application/x-example"), (None, "text/example")]:
            reply = io.BytesIO(b"file")
            reply.headers = {"Content-Type": mime, "Content-Length": "4"}
            with patch.object(media, "open_credentialed_url", return_value=reply):
                path, shown = await relay.download_with_name(
                    "http://127.0.0.1/relay/media/synthetic", suggested_name=name
                )
            result["downloads"].append(dict(
                name=name, mime=mime, suffix=Path(path).suffix, shown=shown,
            ))
            Path(path).unlink()
    return result


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        os.environ.update(HOME=folder, TMPDIR=folder, HERMES_HOME=folder, HERMES_DISABLE_LAZY_INSTALLS="1")
        print(json.dumps(builtin_types() if sys.argv[1:] == ["--types"] else asyncio.run(record()), indent=2))
