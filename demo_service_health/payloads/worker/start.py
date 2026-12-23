"""Publish the health answers that the service will give."""

from common import PLAN, finish

finish({"plan": PLAN}, "demo_health_plan_ready")
