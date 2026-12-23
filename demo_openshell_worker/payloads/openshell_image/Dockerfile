FROM ghcr.io/nvidia/openshell-community/sandboxes/base:latest@sha256:aeef1c63f00e2913ea002ccb3aaf925f338b5c5d70e63576f0d95c16a138044e

USER root
# Use the system Python. The one in /sandbox/.venv is outside what a step may read.
ENV PATH=/usr/bin:/bin:/usr/local/bin
