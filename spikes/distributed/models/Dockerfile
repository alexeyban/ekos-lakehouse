# Spike P8.2: the client of the model run. `docker build -t ekos-p82-client spikes/distributed/models`
FROM python:3.12-slim
RUN pip install --no-cache-dir "pyiceberg[pyarrow,s3fs]==0.10.0" ballista==56.0.0 pandas==2.3.3
WORKDIR /spike
