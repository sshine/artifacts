{{/*
artifact chart helpers, in the shape every chart in this family keeps them.
*/}}
{{- define "artifact.name" -}}
{{- default .Chart.Name .Values.nameOverride | trunc 63 | trimSuffix "-" }}
{{- end }}

{{- define "artifact.fullname" -}}
{{- if .Values.fullnameOverride }}
{{- .Values.fullnameOverride | trunc 63 | trimSuffix "-" }}
{{- else }}
{{- printf "%s" (include "artifact.name" .) | trunc 63 | trimSuffix "-" }}
{{- end }}
{{- end }}

{{- define "artifact.chart" -}}
{{- printf "%s-%s" .Chart.Name .Chart.Version | replace "+" "_" | trunc 63 | trimSuffix "-" }}
{{- end }}

{{- define "artifact.labels" -}}
helm.sh/chart: {{ include "artifact.chart" . }}
{{ include "artifact.selectorLabels" . }}
{{- if .Chart.AppVersion }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
{{- end }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
{{- end }}

{{- define "artifact.selectorLabels" -}}
app.kubernetes.io/name: {{ include "artifact.name" . }}
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end }}

{{- define "artifact.serviceAccountName" -}}
{{- if .Values.serviceAccount.create }}
{{- default (include "artifact.fullname" .) .Values.serviceAccount.name }}
{{- else }}
{{- default "default" .Values.serviceAccount.name }}
{{- end }}
{{- end }}

{{- define "artifact.image" -}}
{{- $tag := default .Chart.AppVersion .Values.image.tag -}}
{{- printf "%s:%s" .Values.image.repository $tag -}}
{{- end }}

{{- define "artifact.claimName" -}}
{{- default (include "artifact.fullname" .) .Values.persistence.existingClaim -}}
{{- end }}
