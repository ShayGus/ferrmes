import os

["aé€😀".encode(n) for n in ("utf-8", "utf-16-le", "utf-16-be", "utf-16", "UTF_16LE", "utf-8-sig")]

["aя".encode("cp1251"), "aя".encode("koi8-r"), "日本".encode("shift_jis"), "日本".encode("euc-jp"), "中".encode("gbk"), "中".encode("gb18030"), "한".encode("euc-kr"), "€".encode("cp1252"), "é".encode("latin-1"), "é".encode("iso-8859-15")]

"a\n\t\\é€😀'\"\x00".encode("unicode_escape")

["a€b".encode(n, w) for n in ("ascii", "latin-1", "cp1251", "shift_jis") for w in ("ignore", "replace", "backslashreplace", "xmlcharrefreplace")]

"a€b".encode("ascii")

"aé€b".encode("latin-1")

"a日本b".encode("cp1252")

"a".encode("nothing")

[b"\xff\xfea\x00", b"\xfe\xff\x00a", b"a\x00"][0].decode("utf-16")

[b"\xfe\xff\x00a".decode("utf-16"), b"a\x00=\xd8\x00\xde".decode("utf-16-le"), b"\x00a".decode("utf-16-be"), b"\xef\xbb\xbfa".decode("utf-8-sig"), b"a".decode("utf-8-sig")]

b"a\x00b".decode("utf-16-le")

b"a\x00=\xd8a\x00".decode("utf-16-le")

b"a\x00=\xd8".decode("utf-16-le")

[b"a\x00=\xd8a\x00".decode("utf-16-le", w) for w in ("replace", "ignore", "backslashreplace")]

[b"\xff\xc0".decode("cp1251"), b"\xe9\x80".decode("latin-1"), b"\x93\xfa".decode("shift_jis"), b"\xc4\xe3".decode("gbk"), b"\xb0\xa1".decode("euc-kr"), b"\x80\x81".decode("cp1252", "replace")]

b"a\x81".decode("cp1252")

b"a\x93".decode("shift_jis")

b"a\xff\xffb".decode("gbk")

[b"a\xe2\x82b\xff".decode("utf-8", w) for w in ("replace", "ignore", "backslashreplace")]

b"a\xe2\x82b".decode()

b"a\xe2\x82".decode("utf-8")

b"\xff".decode("utf-8", errors="strict")

b"\xe9".decode("ascii")
