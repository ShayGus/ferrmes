import argparse, contextlib, io, sys
def parser(**more):
    made = argparse.ArgumentParser(prog="/kanban", description="What the boards do. " * 8, epilog="The end.", exit_on_error=False, **more)
    made.add_argument("--board", metavar="SLUG", help="The board")
    parts = made.add_subparsers(dest="action", metavar="ACTION", title="actions")
    new = parts.add_parser("create", aliases=["new"], help="Make a task", description="Makes a task.")
    new.add_argument("title", nargs="+", help="The title")
    new.add_argument("-p", "--priority", type=int, default=0, help="The rank (now %(default)s)")
    new.add_argument("--kind", choices=("a", "b"), help=argparse.SUPPRESS)
    new.add_argument("--json", action="store_true")
    new.add_argument("--skill", action="append", dest="skills")
    new.add_argument("--ids", nargs="*", default=None)
    parts.add_parser("list", help="All tasks").add_argument("--status", required=True, choices=["ready", "done"])
    return made
def told(words, **more):
    out, bad = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(bad):
        try:
            done = sorted(vars(parser(**more).parse_args(words)).items())
        except SystemExit as end:
            done = ["end", end.code]
        except argparse.ArgumentError as error:
            done = ["error", str(error)]
    return [done, out.getvalue(), bad.getvalue()]

told(["create", "a", "b", "--priority", "5", "--json"])

told(["new", "a", "-p7", "--skill", "x", "--skill=y", "--ids", "1", "2"])

told(["--board", "one", "list", "--status", "done"])

told(["list"])

told(["list", "--status", "no"])

told(["create"])

told(["create", "x", "--priority", "many"])

told(["create", "x", "--kind", "c"])

told(["what"])

told([])

told(["list", "--status", "done", "--more"])

told(["create", "--pri", "3", "x", "--", "-y"])

told(["-h"])

told(["create", "--help"])

parser().format_usage()

parser(add_help=False, usage="%(prog)s [more]").format_help()

args = parser().parse_args(["create", "x"])
[args.title, args.json, args.kind, "title" in args, hasattr(args, "no"), repr(args)]

[type(action).__name__ for action in parser()._actions]

[sorted(action.choices) for action in parser()._actions if isinstance(action, argparse._SubParsersAction)]
