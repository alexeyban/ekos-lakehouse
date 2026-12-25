# Sail as its documentation builds it for a trial: the published wheel in a Python image. Not a production image.
ARG PYTHON_VERSION=3.12
FROM python:${PYTHON_VERSION}-slim
ARG PYSAIL_VERSION
ARG PYSPARK_VERSION=4.2.1
RUN pip install --no-cache-dir "pysail==${PYSAIL_VERSION}" "pyspark-client==${PYSPARK_VERSION}"
ENTRYPOINT ["/usr/local/bin/sail"]
