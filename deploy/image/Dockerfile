# The image of a native project (EKOS RFC 0308): `ekos-lakehouse`, `ekos-lake` and Dagster with dbt-duckdb for
# the marts. No Trino, no dbt-trino, no JVM.
#
#   docker build -f deploy/image/Dockerfile -t ekos-lakehouse-native .
#
# The project is mounted at /project: ekos.toml, lake.toml, pipeline/ and the ledger. One image, three uses:
#
#   docker run … ekos-lakehouse-native                                  # Dagster, on port 3000
#   docker run … ekos-lakehouse-native ekos-lake serve                  # the SQL endpoint of lake.toml
#   docker run … ekos-lakehouse-native ekos-lakehouse lakehouse load    # any one command
#
# No BuildKit-only syntax: a distribution's Docker may have the classic builder alone.

FROM rust:1.98-slim-bookworm AS binaries
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential git pkg-config ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# What the binary has inside (`lakehouse install`), and not all of deploy/: a changed chart would compile
# everything again.
COPY deploy/docker-compose.lakehouse.yml deploy/docker-compose.home.yml deploy/docker-compose.native.yml ./deploy/
COPY deploy/dagster ./deploy/dagster
COPY deploy/lakekeeper ./deploy/lakekeeper
COPY deploy/otel ./deploy/otel
COPY deploy/polaris ./deploy/polaris
COPY deploy/seaweedfs ./deploy/seaweedfs
COPY deploy/trino ./deploy/trino
COPY tools ./tools
# Lower this on a machine short of memory: each job can take over a gigabyte.
ARG CARGO_BUILD_JOBS=""
RUN if [ -z "$CARGO_BUILD_JOBS" ]; then unset CARGO_BUILD_JOBS; fi \
    && CARGO_INCREMENTAL=0 CARGO_NET_GIT_FETCH_WITH_CLI=true \
       cargo build --release --locked -p ekos-lake -p ekos-lakehouse --features ekos-lakehouse/oracle \
    && strip target/release/ekos-lake target/release/ekos-lakehouse \
    && mkdir /out && cp target/release/ekos-lake target/release/ekos-lakehouse /out/

FROM python:3.12.15-slim
# git: the pipeline repository. libaio: Oracle's Instant Client, when one is mounted at /opt/oracle; its
# library has another name in this Debian than the client looks for.
RUN apt-get update \
    && apt-get install -y --no-install-recommends git ca-certificates libaio1t64 \
    && ln -s /usr/lib/x86_64-linux-gnu/libaio.so.1t64 /usr/lib/x86_64-linux-gnu/libaio.so.1 \
    && rm -rf /var/lib/apt/lists/* \
    # The mounted repository may belong to another user id.
    && git config --system --add safe.directory '*'
# dbt-duckdb writes the marts file with the version of DuckDB that its readers are pinned to.
RUN pip install --no-cache-dir \
      dagster==1.13.26 dagster-webserver==1.13.26 dbt-duckdb==1.11.1 duckdb==1.5.6
ENV EKOS_LH_DUCKDB_EXTENSIONS=/opt/duckdb/extensions
RUN python -c "import duckdb; c = duckdb.connect(); \
c.execute(\"SET extension_directory = '/opt/duckdb/extensions'\"); \
c.execute('INSTALL httpfs'); c.execute('INSTALL iceberg'); c.execute('INSTALL avro')" \
    && chmod -R a+rX /opt/duckdb
COPY --from=binaries /out/ /usr/local/bin/
COPY deploy/image/entrypoint.sh /usr/local/bin/ekos-native-entrypoint
COPY LICENSE /opt/ekos-lakehouse/LICENSE
RUN chmod 755 /usr/local/bin/* \
    && useradd --create-home --uid 1000 ekos && mkdir /project && chown ekos:ekos /project
USER ekos
WORKDIR /project
ENV EKOS_LH_PROJECT=/project \
    DAGSTER_HOME=/project/.dagster \
    LD_LIBRARY_PATH=/opt/oracle \
    PYTHONUNBUFFERED=1
LABEL org.opencontainers.image.source="https://github.com/alexeyban/ekos-lakehouse" \
      org.opencontainers.image.description="EKOS Lakehouse, native engine: ekos-lake, ekos-lakehouse and Dagster" \
      org.opencontainers.image.licenses="MIT"
VOLUME /project
EXPOSE 3000 5433
ENTRYPOINT ["/usr/local/bin/ekos-native-entrypoint"]
CMD ["dagster", "dev", "-h", "0.0.0.0", "-p", "3000", "-f", "pipeline/dagster/definitions.py"]
