import time, datetime as d, zoneinfo
from datetime import datetime, timedelta, timezone, date, UTC
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

[isinstance(time.time(), float), isinstance(time.time_ns(), int), abs(time.time() - time.time_ns() / 1e9) < 1, time.monotonic() <= time.monotonic(), time.perf_counter() > 0, time.sleep(0)]

time.sleep(-1)

t = time.gmtime(1700000000)
[t, t.tm_year, t[0], t.tm_zone, t.tm_gmtoff, len(t), tuple(t), time.strftime("%Y-%m-%d %H:%M:%S", t), time.mktime(t), time.localtime(1700000000) == t, time.ctime(0), time.asctime(t)]

time.strftime("%a %A %b %B %c %d %H %I %j %m %M %p %S %U %w %W %x %X %y %Y %% %e %D %F %T %R %r %n%t%h %C %G %g %V %u %k %l %P %Z %z", time.gmtime(1700000000))

[time.strftime("%-d/%-m %_H %Q x%", time.gmtime(1700000000)), time.strftime("", time.gmtime(0)), time.strptime("2024-02-03 04:05", "%Y-%m-%d %H:%M"), time.strftime("%Y", (2024, 1, 2, 3, 4, 5, 0, 2, 0))]

time.gmtime(1e20)

a = datetime(2024, 2, 29, 12, 30, 15, 123456, tzinfo=UTC)
[a, str(a), a.isoformat(), a.isoformat(" "), a.isoformat(timespec="seconds"), a.isoformat(timespec="milliseconds"), a.isoformat("T", "minutes"), a.isoformat(timespec="hours"), a.timestamp(), a.date(), a.time(), a.timetz(), a.weekday(), a.isoweekday(), a.isocalendar(), a.toordinal(), a.utcoffset(), a.tzname(), a.dst(), a.year, a.microsecond, a.fold, a.tzinfo is UTC, a.timetuple(), a.utctimetuple().tm_isdst, a.ctime()]

[datetime(2024, 1, 2), str(datetime(2024, 1, 2)), datetime(2024, 1, 2, 3, 4, 5), datetime(2024, 1, 2, microsecond=5), datetime(2024, 1, 2, fold=1), str(datetime(1, 1, 1)), datetime.min, datetime.max]

[datetime(2024, 1, 2).isoformat(timespec=x) for x in ["auto", "microseconds"]]

datetime(2024, 1, 2).isoformat(timespec="x")

datetime(2024, 13, 1)

datetime(2023, 2, 29)

datetime(0, 1, 1)

datetime(2024, 1, 1, 24)

datetime(2024, 1, 1, 1, 60)

datetime(2024, 1)

datetime(2024, 1, 1, tzinfo="UTC")

datetime(2024, 1, 1.5)

[datetime.fromisoformat(x) for x in ["2024-01-02", "2024-01-02T03:04", "2024-01-02 03:04:05", "2024-01-02T03:04:05.123", "2024-01-02T03:04:05.123456+02:00", "2024-01-02T03:04:05Z", "20240102T030405", "2024-W01-2", "2024-01-02T03:04:05-0530", "2024-01-02T03"]]

datetime.fromisoformat("hello")

datetime.fromisoformat("2024-13-01")

datetime.fromisoformat("2024-01-02T25:00")

datetime.fromisoformat("")

datetime.fromisoformat(5)

[datetime.fromtimestamp(0, UTC), datetime.fromtimestamp(1700000000.123456, tz=timezone.utc), datetime.fromtimestamp(1700000000.9999999, UTC), datetime.fromtimestamp(-1.5, UTC), datetime.fromtimestamp(1700000000), datetime.fromtimestamp(5, timezone(timedelta(hours=2))), datetime.fromtimestamp(0.0000005, UTC), datetime.fromtimestamp(0.0000015, UTC)]

datetime.fromtimestamp(1e12, UTC)

datetime.fromtimestamp(1e20, UTC)

datetime.fromtimestamp(float("nan"), UTC)

datetime.fromtimestamp("a")

n = datetime.now(UTC)
m = datetime.now()
[abs(n.timestamp() - time.time()) < 5, abs(m.timestamp() - time.time()) < 5, m.tzinfo, n.tzinfo, (datetime.now(UTC) - n) < timedelta(seconds=5)]

a = datetime(2024, 1, 31, 23, 0, tzinfo=UTC)
b = datetime(2024, 2, 1, 1, 0, tzinfo=timezone(timedelta(hours=2)))
[a == b, a < b, a - b, a + timedelta(hours=2), a - timedelta(days=31), timedelta(1) + a, b.astimezone(UTC), a.astimezone(timezone(timedelta(hours=-5, minutes=-30), "X")).tzname(), max(a, b), a.replace(tzinfo=None), a.replace(day=1, hour=5), a.replace(tzinfo=None) == a, hash(a) == hash(b), sorted([b + timedelta(1), a])]

datetime(2024, 1, 1) < datetime(2024, 1, 1, tzinfo=UTC)

datetime(2024, 1, 1) - datetime(2024, 1, 1, tzinfo=UTC)

datetime(9999, 12, 31) + timedelta(days=1)

datetime(2024, 1, 1) + 5

[timedelta(), timedelta(1), timedelta(days=-1, seconds=5), timedelta(hours=1.5), timedelta(weeks=1, milliseconds=5), timedelta(microseconds=-1), timedelta(seconds=0.1), timedelta(minutes=90), timedelta(days=0.5, seconds=0.0000005)]

[str(timedelta(1)), str(timedelta(-1)), str(timedelta(2, 3661, 5)), str(timedelta(seconds=59)), str(timedelta(days=-2, hours=3))]

t = timedelta(days=1, seconds=2, microseconds=3)
[t.days, t.seconds, t.microseconds, t.total_seconds(), t * 2, 2 * t, t * 1.5, t / 2, t / timedelta(hours=1), t // timedelta(hours=1), t % timedelta(hours=1), -t, abs(-t), t > timedelta(1), t == timedelta(1, 2, 3), bool(t), bool(timedelta(0)), t // 2, timedelta.max, timedelta.min, sum([t, t], timedelta())]

timedelta(1) / 0

timedelta(1) / timedelta(0)

timedelta(days=10**10)

timedelta("a")

timedelta(1) + 5

[timezone.utc, str(timezone.utc), timezone(timedelta(0)) is timezone.utc, timezone(timedelta(hours=5, minutes=30)), str(timezone(timedelta(hours=-5))), timezone(timedelta(hours=1), "CET"), str(timezone(timedelta(hours=1), "CET")), timezone(timedelta(hours=1)).utcoffset(None), timezone.utc.tzname(None), timezone.utc == timezone(timedelta(0)), UTC is timezone.utc]

timezone(timedelta(hours=24))

timezone(5)

z = ZoneInfo("America/New_York")
a = datetime(2024, 7, 1, 12, tzinfo=z)
b = datetime(2024, 1, 1, 12, tzinfo=z)
[z, str(z), z.key, z is ZoneInfo("America/New_York"), a, str(a), str(b), a.tzname(), b.tzname(), a.dst(), b.dst(), a.timestamp(), a.astimezone(UTC), datetime.fromtimestamp(1700000000, z).isoformat(), z.utcoffset(a), a.timetuple().tm_isdst, a - b, a.strftime("%Z %z %:z")]

z = ZoneInfo("Europe/Berlin")
r = [datetime(2024, 10, 27, 2, 30, tzinfo=z, fold=f) for f in (0, 1)]
g = [datetime(2024, 3, 31, 2, 30, tzinfo=z, fold=f) for f in (0, 1)]
[[str(x), x.tzname(), x.timestamp()] for x in r + g] + [str(datetime.fromtimestamp(x, z)) + str(datetime.fromtimestamp(x, z).fold) for x in (1729989000, 1729992600, 1711848600)]

[ZoneInfo("Asia/Jerusalem").utcoffset(datetime(2024, 8, 1)), ZoneInfo("Asia/Kolkata").tzname(datetime(2024, 8, 1)), ZoneInfo("UTC").tzname(datetime(2024, 8, 1)), ZoneInfo("Etc/GMT+5").tzname(datetime(2024, 8, 1)), ZoneInfo("Asia/Dubai").tzname(datetime(2024, 8, 1)), datetime(1900, 1, 1, tzinfo=ZoneInfo("Europe/Paris")).utcoffset(), datetime(2060, 7, 1, tzinfo=ZoneInfo("Europe/Paris")).isoformat()]

ZoneInfo("Nope/Zone")

ZoneInfo("europe/berlin")

ZoneInfo("../etc/passwd")

ZoneInfo("/etc/localtime")

try:
    ZoneInfo("Foo")
except (ZoneInfoNotFoundError, ValueError) as e:
    r = [str(e), isinstance(e, KeyError), type(e).__name__]
r

"Asia/Tokyo" in zoneinfo.available_timezones()

[datetime.strptime("2024-01-02 03:04:05", "%Y-%m-%d %H:%M:%S"), datetime.strptime("2024-01-02T03:04:05+0200", "%Y-%m-%dT%H:%M:%S%z"), datetime.strptime("2024-01-02T03:04:05+02:00", "%Y-%m-%dT%H:%M:%S%z"), datetime.strptime("2024-01-02T03:04:05Z", "%Y-%m-%dT%H:%M:%S%z"), datetime.strptime("12:30", "%H:%M"), datetime.strptime("Jan 5 2024 3PM", "%b %d %Y %I%p"), datetime.strptime("2024-01-02T03:04:05.25", "%Y-%m-%dT%H:%M:%S.%f")]

datetime.strptime("x", "%Y")

datetime.strptime("2024-01-02 rest", "%Y-%m-%d")

a = datetime(2024, 2, 9, 5, 6, 7, 89, tzinfo=UTC)
[a.strftime("%Y-%m-%dT%H:%M:%S.%f%z"), a.strftime("%A, %Y-%m-%d %H:%M %Z"), a.strftime("%a %-d %b"), a.replace(tzinfo=None).strftime("[%Z%z]"), format(a, "%H:%M"), format(a), a.strftime("%s"), a.strftime("%Y%m%d_%H%M%S"), a.strftime("%I:%M %p")]

x = date(2024, 5, 6)
[x, str(x), x.isoformat(), x + timedelta(days=30), x - timedelta(days=1), x - date(2024, 1, 1), x < date(2024, 5, 7), x == date(2024, 5, 6), x.weekday(), x.strftime("%d.%m.%Y"), x.replace(year=2025), date.fromisoformat("2024-02-03"), x.toordinal(), date.fromordinal(738000), x.isocalendar(), x.timetuple().tm_yday, datetime.combine(x, d.time(5, 6)), d.time(5, 6, 7), str(d.time(5, 6, 7, 8)), d.time.fromisoformat("04:05"), date.today() == datetime.now().date(), isinstance(datetime.now(), date)]

date.fromisoformat("2024-02-30")

datetime.combine(date(2024, 1, 2), d.time(3, 4), tzinfo=UTC)
