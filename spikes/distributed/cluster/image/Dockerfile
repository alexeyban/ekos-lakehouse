# Spike P8.2: where the spike's own binaries run. They are built on the host and mounted, so the image has the
# host's C library (Ubuntu 26.04) and, for the model runner, Python with pyarrow.
#   docker build -t ekos-p82-ubuntu spikes/distributed/cluster/image
FROM ubuntu:26.04
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates python3 python3-pip \
    && rm -rf /var/lib/apt/lists/* && pip install --no-cache-dir --break-system-packages pyarrow==27.0.0
