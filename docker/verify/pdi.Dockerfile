# EKOS RFC 0282: Pentaho Data Integration CE for the differential run. Built only from a PDI zip
# the owner supplies (build.sh checks its SHA-256); the image is never published.
FROM eclipse-temurin:11-jre

ARG PDI_ZIP=pdi.zip
ARG PDI_VERSION
ARG PDI_SHA256

RUN apt-get update \
 && apt-get install -y --no-install-recommends unzip \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --create-home --uid 10001 pdi

COPY ${PDI_ZIP} /tmp/pdi.zip
RUN echo "${PDI_SHA256}  /tmp/pdi.zip" | sha256sum -c - \
 && unzip -q /tmp/pdi.zip -d /opt \
 && rm /tmp/pdi.zip \
 && chmod +x /opt/data-integration/*.sh \
 && chown -R pdi:pdi /opt/data-integration

LABEL org.ekos.pdi.version="${PDI_VERSION}" org.ekos.pdi.sha256="${PDI_SHA256}"
ENV KETTLE_HOME=/home/pdi PENTAHO_DI_JAVA_OPTIONS="-Xms256m -Xmx2g"
USER pdi
WORKDIR /opt/data-integration
