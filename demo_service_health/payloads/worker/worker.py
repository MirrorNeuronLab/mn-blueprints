"""Serve a health endpoint that fails once, so that Core has a change to report."""

import json
import os
import threading
import time
from contextlib import closing
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, HTTPServer

from common import PLAN, finish, path
from mn_sdk.blueprint.motifs import run_supervised_service

port = int(os.environ["MN_PORT_HEALTH"])
answers = []


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/live":
            status = 200
        elif self.path == "/health":
            status = PLAN[min(len(answers), len(PLAN) - 1)]
            answers.append(status)
        else:
            status = 404
        self.send_response(status)
        self.end_headers()

    def log_message(self, *_args):
        pass


def live(_):
    # Not /health: only Core's probes count towards the plan.
    with closing(HTTPConnection("127.0.0.1", port, timeout=2)) as client:
        client.request("GET", "/live")
        return client.getresponse().status == 200


def serve_until_watched(ctx):
    deadline = time.monotonic() + float(os.environ["MN_DEMO_SERVICE_SECONDS"])
    while not path("registry.json").exists():
        if time.monotonic() > deadline:
            raise TimeoutError(f"The watch step did not finish; probes: {answers}")
        ctx.stop_event.wait(0.2)


with HTTPServer(("127.0.0.1", port), Handler) as server:
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    run_supervised_service(
        serve_until_watched,
        start=lambda _: thread.start(),
        ready=live,
        health=live,
        stop=lambda _: server.shutdown() if thread.is_alive() else None,
        max_cycles=1,
    )

served = {"port": port, "answers": answers}
path("served.json").write_text(json.dumps(served))
finish(served, "demo_health_service_stopped")
