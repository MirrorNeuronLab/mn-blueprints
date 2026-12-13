"""Domain functions shared by the decorated example and the staged workers."""


def normalize(incident):
    return {
        "service": incident["service"],
        "severity": int(incident["severity"]),
        "normalized": True,
    }


def summarize(incident):
    return {"status": "ready", "incident": incident, "compiler": "mn-python-sdk"}
