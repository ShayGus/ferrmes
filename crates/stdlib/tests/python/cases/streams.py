import asyncio, os, socket

r = []
async def talk(reader, writer):
    line = await reader.readline()
    r.append([type(reader).__name__, type(writer).__name__, line, writer.is_closing()])
    r.append(writer.get_extra_info("socket").getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12)[:4] == os.getpid().to_bytes(4, "little"))
    writer.write(line.upper())
    writer.write(b"")
    await writer.drain()
    rest = await reader.read()
    r.append([rest, reader.at_eof()])
    writer.close()
    await writer.wait_closed()
    r.append(writer.is_closing())
def ask():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(f"{T}/a")
    s.sendall(b"hello\nrest")
    answer = s.recv(100)
    s.shutdown(socket.SHUT_WR)
    end = s.recv(100)
    s.close()
    return [answer, end]
server = await asyncio.start_unix_server(talk, path=f"{T}/a", cleanup_socket=False)
r.append([server.is_serving(), os.path.exists(f"{T}/a")])
r.append(await asyncio.to_thread(ask))
server.close()
await server.wait_closed()
r.append([server.is_serving(), os.path.exists(f"{T}/a")])
r

server = await asyncio.start_unix_server(print, f"{T}/b")
server.close()
await server.wait_closed()
os.path.exists(f"{T}/b")

asyncio.start_unix_server(print, f"{T}/no/b")

a = await asyncio.start_unix_server(print, f"{T}/c")
b = await asyncio.start_unix_server(print, f"{T}/c")
[a.is_serving(), b.is_serving(), a.close(), b.close(), os.path.exists(f"{T}/c")]

open(f"{T}/d", "w").close()
await asyncio.start_unix_server(print, f"{T}/d")

r = []
async def short(reader, writer):
    r.append(await reader.readexactly(2))
    try:
        await reader.readexactly(5)
    except asyncio.IncompleteReadError as error:
        r.append([str(error), error.partial, error.expected])
    writer.close()
async def long(reader, writer):
    try:
        await reader.readline()
    except ValueError as error:
        r.append(str(error))
    writer.close()
def send(text):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(f"{T}/a")
    s.sendall(text)
    s.shutdown(socket.SHUT_WR)
    s.recv(10)
    s.close()
server = await asyncio.start_unix_server(short, f"{T}/a")
await asyncio.to_thread(send, b"abcd")
server.close()
await server.wait_closed()
server = await asyncio.start_unix_server(long, f"{T}/a", limit=4)
await asyncio.to_thread(send, b"abcdefgh")
server.close()
await server.wait_closed()
r
