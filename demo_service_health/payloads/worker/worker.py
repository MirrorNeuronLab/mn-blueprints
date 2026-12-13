"""Keep a monitored HTTP health endpoint available for the configured interval."""
from contextlib import closing
from dataclasses import asdict
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
import threading

from mn_sdk.blueprint.motifs import run_supervised_service
from mn_sdk.blueprint.steps import StepContext, send_output


class HealthHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path != "/health":
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(b'{"status":"ok"}')

    def log_message(self, *_args):
        pass


step = StepContext.from_environment()
port = int(step.config.get("service", {}).get("port") or 18081)
with HTTPServer(("0.0.0.0", port), HealthHandler) as server:
    thread = threading.Thread(target=server.serve_forever, daemon=True)

    def healthy(_):
        with closing(HTTPConnection("127.0.0.1", port, timeout=2)) as client:
            client.request("GET", "/health")
            return client.getresponse().status == 200

    run_supervised_service(
        lambda ctx: ctx.stop_event.wait(float(os.environ.get("MN_DEMO_SERVICE_SECONDS", "15"))),
        start=lambda _: thread.start(), health=healthy, stop=lambda _: server.shutdown() if thread.is_alive() else None, max_cycles=1,
    )

event = {"type": "demo_health_service_ready", "payload": {"port": port, "path": "/health"}}
result = {"demo": os.environ["MN_BLUEPRINT_ID"], "step": step.step_id,
          "service": {"name": "demo-health", "port": port, "healthy": True}}
print(json.dumps(asdict(send_output({"result": result, "observations": [event]}, events=[event]))))
