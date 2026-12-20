{{- define "lh.name" -}}
{{- if contains "ekos-lakehouse" .Release.Name }}{{ .Release.Name | trunc 50 | trimSuffix "-" }}{{ else }}{{ printf "%s-ekos-lakehouse" .Release.Name | trunc 50 | trimSuffix "-" }}{{ end }}
{{- end }}

{{- define "lh.labels" -}}
app.kubernetes.io/name: ekos-lakehouse
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
helm.sh/chart: {{ .Chart.Name }}-{{ .Chart.Version }}
{{- end }}

{{- define "lh.selector" -}}
app.kubernetes.io/name: ekos-lakehouse
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end }}

{{- define "lh.image" -}}
{{ .Values.image.repository }}:{{ .Values.image.tag | default .Chart.AppVersion }}
{{- end }}

{{- define "lh.serviceAccount" -}}
{{- if .Values.serviceAccount.create }}{{ .Values.serviceAccount.name | default (include "lh.name" .) }}{{ else }}{{ .Values.serviceAccount.name | default "default" }}{{ end }}
{{- end }}

{{- define "lh.podSecurity" -}}
runAsNonRoot: true
runAsUser: 1000
runAsGroup: 1000
fsGroup: 1000
fsGroupChangePolicy: OnRootMismatch
seccompProfile: {type: RuntimeDefault}
{{- end }}

{{- define "lh.containerSecurity" -}}
allowPrivilegeEscalation: false
capabilities: {drop: [ALL]}
{{- end }}

{{/* Secrets and settings of a container that works on the project. */}}
{{- define "lh.env" -}}
envFrom:
  {{- range .Values.secretEnvFrom }}
  - secretRef: {name: {{ . | quote }}}
  {{- end }}
  {{- if .Values.sandbox.enabled }}
  - secretRef: {name: {{ include "lh.name" . }}-sandbox}
  {{- end }}
env:
  - {name: HOME, value: /tmp}
  {{- range $k, $v := .Values.env }}
  - {name: {{ $k }}, value: {{ $v | quote }}}
  {{- end }}
{{- end }}
