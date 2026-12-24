import random, secrets, uuid

[0 <= random.random() < 1, 1 <= random.uniform(1, 2) <= 2, random.randint(3, 3), random.randrange(5) in range(5), random.randrange(0, 10, 5) in (0, 5), random.choice([7]), sorted(random.sample([1, 2, 3], 3)), 0 <= random.getrandbits(8) < 256]

random.randint(3, 1)

random.randrange(0)

random.randrange(3, 3)

random.choice([])

random.sample([1], 2)

x = [1, 2, 3]
random.shuffle(x)
r = random.Random(5)
[sorted(x), 0 <= r.random() < 1, 1 <= r.uniform(1, 2) <= 2, r.randint(2, 2), r.choice("a"), random.SystemRandom().randint(1, 1)]

[len(secrets.token_hex(4)), len(secrets.token_urlsafe(16)), len(secrets.token_bytes(3)), len(secrets.token_hex()), secrets.randbelow(1), secrets.choice("a"), 0 <= secrets.randbits(3) < 8, secrets.token_hex(0)]

secrets.randbelow(0)

u = uuid.UUID("12345678123456781234567812345678")
[u, str(u), u.hex, u.bytes, u.int, u == uuid.UUID("{12345678-1234-5678-1234-567812345678}"), u.version, u.urn, uuid.UUID(bytes=b"\0" * 16)]

[len(str(uuid.uuid4())), uuid.uuid4().version, len(uuid.uuid4().hex), uuid.uuid4() == uuid.uuid4(), uuid.uuid5(uuid.NAMESPACE_URL, "http://x"), uuid.uuid5(uuid.NAMESPACE_DNS, "é"), uuid.uuid4().version]

uuid.UUID("abc")

uuid.UUID("z" * 32)

uuid.UUID()
