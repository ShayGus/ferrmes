"""Record the setup of WhatsApp Business (`hermes whatsapp-cloud`) of Hermes v1.0.8, in a terminal.

    whatsapp_business_setup_oracle.py HERMES CASES > ANSWERS

A case has `env` (the `.env` before the setup, as a text) and `answers`: what the person types at each question, in
their order. null is the end of the input (Ctrl+D). The answer has `shown` (what the terminal shows, with each
question), `questions` (each question, and if it hides the answer), `result` (the exit code of the wizard) and `env`
(the `.env` after it). A new verify token is TOKEN. The script opens no connection.
"""
import builtins
import contextlib
import getpass
import io
import json
import os
from pathlib import Path
import secrets
import sys
import tempfile

HERMES, CASES = sys.argv[1:]
sys.path.insert(0, HERMES)
sys.dont_write_bytecode = True


def run(case):
    # Hermes also puts each saved value into the variables of the process.
    environment = dict(os.environ)
    try:
        return run_in(case)
    finally:
        os.environ.clear()
        os.environ.update(environment)


def run_in(case):
    with tempfile.TemporaryDirectory() as home:
        os.environ.update({"HERMES_HOME": home, "HOME": home})
        Path(home, ".env").write_text(case.get("env", ""))
        from plugins.platforms.whatsapp_cloud import setup_wizard

        answers, questions, shown = list(case["answers"]), [], io.StringIO()

        def asker(hides):
            def ask(question=""):
                questions.append([question, hides])
                shown.write(question)
                answer = answers.pop(0) if answers else None
                if answer is None:
                    raise EOFError
                if not hides:
                    shown.write(answer)
                shown.write("\n")
                return answer
            return ask

        saved = builtins.input, getpass.getpass, setup_wizard.line_input, secrets.token_urlsafe, sys.stdin.isatty
        builtins.input, getpass.getpass, setup_wizard.line_input = asker(False), asker(True), asker(False)
        secrets.token_urlsafe, sys.stdin.isatty = (lambda size: "TOKEN"), (lambda: True)
        try:
            with contextlib.redirect_stdout(shown):
                result = setup_wizard.run_whatsapp_cloud_setup()
        finally:
            builtins.input, getpass.getpass, setup_wizard.line_input, secrets.token_urlsafe, sys.stdin.isatty = saved
        env = Path(home, ".env").read_text()
        return {**case, "shown": shown.getvalue().replace(home, "HOME"), "questions": questions, "result": result,
                "env_after": env, "left": len(answers)}


print(json.dumps([run(case) for case in json.loads(Path(CASES).read_text())], ensure_ascii=False, indent=1))
