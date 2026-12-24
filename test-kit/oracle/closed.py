"""No case may reach a real server. `close()` puts this program and all that it starts into a network of its own, which has only
127.0.0.1 and ::1. A false server is there, and each other address is "unreachable"."""
import fcntl
import os
import socket
import struct

SIOCSIFFLAGS, UP_AND_RUNNING = 0x8914, 0x41


def close():
    if [name for _, name in socket.if_nameindex()] != ["lo"]:
        # Without the rights of root, a program can do this only as the root of a user namespace of its own.
        os.unshare(os.CLONE_NEWNET if os.geteuid() == 0 else os.CLONE_NEWNET | os.CLONE_NEWUSER)
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as near:
        fcntl.ioctl(near, SIOCSIFFLAGS, struct.pack("16sH", b"lo", UP_AND_RUNNING))
