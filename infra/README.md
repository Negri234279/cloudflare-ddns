# infra/

Infraestructura de `cloudflare-ddns`: imagen Docker + stacks de observabilidad
por entorno, siguiendo el estándar de [`pi-infra`](https://github.com/Negri234279/pi-infra)
(patrón `apps/_template`).

## Patrón (ligero)

La app es un demonio sin HTTP público: solo expone `/metrics` y `/healthz`. Trae
**únicamente su propio Prometheus**, que scrapea ese `/metrics` por una red
privada y entra en la red compartida `monitoring` con un nombre estable
(`cloudflare-ddns-prometheus`) para que el **Grafana central** lo consulte como
datasource. Del **core** se reutiliza todo lo demás:

| Pieza           | Quién la provee                                             |
| --------------- | ----------------------------------------------------------- |
| Métricas        | Prometheus propio de la app (este stack)                    |
| Logs            | Alloy del core (tail de todos los contenedores) → Loki core |
| Grafana         | Grafana central del core                                    |
| Sondas blackbox | `blackbox-exporter` compartido del core (en `monitoring`)   |
| Alertas         | Alertmanager del core (`alertmanager:9093`)                 |

## Estructura

```
infra/
├── Dockerfile                 # imagen de la app; el build context es la RAÍZ del repo
├── observability/             # fuente única de artefactos
│   ├── grafana/
│   │   ├── dashboards/cloudflare-ddns-overview.json
│   │   └── provisioning/{datasources,dashboards}/…
│   └── prometheus/rules/cloudflare-ddns-alerts.yml
├── dev/                       # stack local para probar (app + prometheus + grafana + blackbox)
│   ├── docker-compose.yml
│   ├── prometheus.yml
│   ├── scrape.d/app.yml
│   └── .env.example
└── prod/                      # stack que se sincroniza a pi-infra (app + prometheus; sin grafana)
    ├── docker-compose.yml
    ├── prometheus.yml         # alerting → alertmanager:9093 (core)
    ├── scrape.d/app.yml       # scrape + sonda /healthz vía blackbox del core
    └── cloudflare-ddns.env.example
```

> **Dockerfile:** vive aquí pero el build context sigue siendo la raíz del repo
> (hace `COPY Cargo.toml Cargo.lock src`). Construir con
> `docker build -f infra/Dockerfile .`. El CI (`release-and-docker.yml`) y el
> compose de dev ya apuntan a esta ruta. No se sincroniza a pi-infra (allí se
> consume la imagen publicada).

## Dev (local)

Los nombres de servicio (`cloudflare-ddns`, `cloudflare-ddns-prometheus`) son los
mismos que en prod, así que los configs de `observability/` sirven igual en
ambos. Los nombres de contenedor llevan sufijo `-dev` para poder coexistir con un
stack de prod en la misma máquina.

```bash
docker compose -f infra/dev/docker-compose.yml up -d --build
docker compose -f infra/dev/docker-compose.yml down -v     # borra datos
```

| Servicio                      | Puerto host         | Para qué                              |
| ----------------------------- | ------------------- | ------------------------------------- |
| app (`cloudflare-ddns`)       | `127.0.0.1:18080`   | `/metrics` y `/healthz`               |
| Prometheus                    | `127.0.0.1:19091`   | UI / API de Prometheus                |
| Grafana                       | `127.0.0.1:13010`   | dashboard "Cloudflare DDNS · Overview"|
| blackbox-exporter             | (interno)           | sonda `/healthz` (panel de probe)     |

- Credenciales de la app (`CF_API_TOKEN` / `CF_ZONE_ID` / `CF_DOMAIN`): se leen
  del `.env` de la **raíz** del repo (no del `.env.example` de `infra/dev/`).
- `OBS_BIND_HOST` ensancha el bind de Grafana/Prometheus más allá de loopback si
  un cliente dockerizado necesita alcanzarlos.
- En dev se incluye un blackbox-exporter propio (config por defecto de la imagen,
  módulo `http_2xx`) para que el panel de sonda tenga datos. En prod esa sonda la
  hace el blackbox del core.

## Prod (pi-infra)

El stack de `prod/` es la fuente de verdad y se **sincroniza** al repo central
`pi-infra` mediante el workflow [`sync-pi-infra.yml`](../.github/workflows/sync-pi-infra.yml)
(contrato en [`scripts/sync-pi-infra.sh`](../scripts/sync-pi-infra.sh)):

```
infra/prod/                        → apps/cloudflare-ddns/
infra/observability/ (sin grafana) → apps/cloudflare-ddns/observability/
dashboards                         → core/grafana/dashboards/cloudflare-ddns/
datasource                         → core/grafana/provisioning/datasources/cloudflare-ddns.yml
root docker-compose.yml include    → - apps/cloudflare-ddns/docker-compose.yml
```

- La PR se abre y auto-mergea; el poller de despliegue de pi-infra la aplica.
- Requiere el secret de repo **`PI_INFRA_SYNC_TOKEN`** (PAT con `contents:write`
  + `pull-requests:write` sobre `pi-infra`).
- La red `monitoring` es **externa** (la crea el core, aquí solo se une).
- Secretos en `cloudflare-ddns.env` en el Pi (gitignored; ver el `.example`).

## Métricas

`GET /metrics` en `METRICS_ADDR` (por defecto `:8080`):

| Métrica                                            | Tipo    |
| -------------------------------------------------- | ------- |
| `cloudflare_ddns_build_info{version,arch,domain,record_type}` | gauge |
| `cloudflare_ddns_current_ip_info{ip}`              | gauge   |
| `cloudflare_ddns_last_run_timestamp_seconds`       | gauge   |
| `cloudflare_ddns_last_success_timestamp_seconds`   | gauge   |
| `cloudflare_ddns_last_update_timestamp_seconds`    | gauge   |
| `cloudflare_ddns_checks_total`                     | counter |
| `cloudflare_ddns_updates_total`                    | counter |
| `cloudflare_ddns_api_calls_total`                  | counter |
| `cloudflare_ddns_errors_total{stage}`              | counter |

Más `up{job="cloudflare-ddns"}` (scrape) y `probe_success{name="app"}` (blackbox).

## Alertas

Reglas en `observability/prometheus/rules/cloudflare-ddns-alerts.yml`, cargadas
por el Prometheus de la app y enrutadas al Alertmanager del core:
`CloudflareDdnsDown`, `CloudflareDdnsNoSuccess`, `CloudflareDdnsErrors`,
`CloudflareDdnsProbeDown`. En dev no hay Alertmanager — las alertas se ven en
`http://127.0.0.1:19091/alerts`.
