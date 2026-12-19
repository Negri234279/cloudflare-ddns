# 🌐 Cloudflare DDNS (Rust)

Actualizador dinámico de DNS (DDNS) para **Cloudflare**, reescrito en **Rust** y empaquetado en una **imagen Docker multi‑arquitectura**, optimizada para **Raspberry Pi 3, 4 y 5** y sistemas Linux x86_64.

Mantiene actualizado automáticamente un registro DNS de tipo **A** de Cloudflare con tu IP pública. Ideal para servidores de juegos, homelabs y conexiones sin IP estática.

---

## ✨ Características

* ✅ Usa la **API oficial de Cloudflare v4**
* ✅ **Auto‑descubre el registro por nombre** y lo crea si no existe (ya no necesitas el `DNS_RECORD_ID`)
* ✅ **No llama a la API si la IP no ha cambiado** (cache local de la última IP)
* ✅ Escrito en **Rust**: binario estático (musl), imagen pequeña y bajo consumo de RAM/CPU
* ✅ **Multi‑arch Docker**:
  * `linux/amd64` (PC / VPS)
  * `linux/arm/v7` (Raspberry Pi 3)
  * `linux/arm64` (Raspberry Pi 4 y 5)
* ✅ **Métricas Prometheus** en `/metrics` (modelo *scrape*, como el resto del homelab)
* ✅ Logs con **fecha y hora local** (configurable con `TZ`)
* ✅ Usuario **no root** (mejor seguridad)
* ✅ **HEALTHCHECK** integrado (HTTP `/healthz`) y **etiquetas OCI** (versión, revisión, fecha…)
* ✅ Stacks de **observabilidad** `infra/dev` e `infra/prod` + **sync automático** a `pi-infra`
* ✅ **Versionado semántico automático** (Semantic Release) + publicación en Docker Hub y GHCR

---

## 📦 Imágenes disponibles

### Docker Hub

```bash
docker pull negrii/cloudflare-ddns:latest
```

### GitHub Container Registry

```bash
docker pull ghcr.io/negri234279/cloudflare-ddns:latest
```

También disponibles por versión (ej. `v2.0.0`).

---

## 🚀 Uso rápido con Docker Compose

### 1️⃣ Crear `.env`

```env
CF_API_TOKEN=xxxxxxxxxxxxxxxxxxxxxxxx
CF_ZONE_ID=yyyyyyyyyyyyyyyyyyyyyyyy
CF_DOMAIN=home.example.com

# Opcionales (valores por defecto mostrados)
CF_RECORD_TYPE=A
CF_TTL=1
CF_PROXIED=false
CF_INTERVAL=300
CF_CREATE_IF_MISSING=true
```

> 💡 `CF_TTL=1` significa **TTL automático** en Cloudflare.
> 💡 Ya **no** hace falta `CF_DNS_RECORD_ID`: el registro se busca por `CF_DOMAIN`.

Consulta [`.env.example`](./.env.example) para la lista completa.

---

### 2️⃣ `docker-compose.yml` (uso independiente)

```yaml
services:
  cloudflare-ddns:
    image: negrii/cloudflare-ddns:latest
    container_name: cloudflare-ddns
    env_file:
      - .env
    environment:
      - TZ=Europe/Madrid
    volumes:
      - ddns-state:/data   # persiste la última IP entre reinicios
    restart: unless-stopped
    # Opcional: exponer /metrics para scrapearlo desde tu Prometheus.
    # ports:
    #   - "8080:8080"

volumes:
  ddns-state:
```

### 3️⃣ Levantar el servicio

```bash
docker compose up -d
docker logs -f cloudflare-ddns
```

> 🏠 **Homelab (pi-infra):** para la integración estándar con observabilidad usa
> los stacks de [`infra/`](./infra/) — ver [Observabilidad](#-observabilidad) más abajo.

---

## 📝 Ejemplo de logs

```text
2026-12-18 02:20:43 🚀 Cloudflare DDNS v2.0.0 running on aarch64 (domain=home.example.com, type=A, interval=300s)
2026-12-18 02:20:44 ✅ record already up to date (203.0.113.45); caching state
2026-12-18 02:25:43 ℹ️ IP unchanged (203.0.113.45)
2026-12-18 02:30:44 🔄 IP changed: 203.0.113.45 → 203.0.113.99
2026-12-18 02:30:45 ✅ DNS updated to 203.0.113.99
```

> En el primer arranque descubre el registro (1 llamada). Mientras la IP no cambie (`ℹ️ IP unchanged`) **no se hace ninguna llamada** a la API.

---

## 🔑 Cómo obtener los datos de Cloudflare

### 🔸 API Token

Crea un **API Token** con permisos: **Zone → DNS → Edit**.

### 🔸 Zone ID

Cloudflare Dashboard → tu dominio → **Overview** → Zone ID.

> El ID del registro DNS ya **no** es necesario: el servicio lo descubre (y lo crea si no existe) a partir de `CF_DOMAIN`.

---

## 🧠 Variables de entorno

| Variable                     | Req. | Por defecto                | Descripción                                             |
| ---------------------------- | :--: | -------------------------- | ------------------------------------------------------- |
| `CF_API_TOKEN`               |  ✅  | —                          | Token de Cloudflare (Zone → DNS → Edit)                 |
| `CF_ZONE_ID`                 |  ✅  | —                          | ID de la zona                                           |
| `CF_DOMAIN`                  |  ✅  | —                          | Nombre completo del registro (ej. `home.example.com`)   |
| `CF_RECORD_TYPE`             |      | `A`                        | Tipo de registro (por ahora solo `A`)                   |
| `CF_TTL`                     |      | `1`                        | TTL en segundos (`1` = automático)                      |
| `CF_PROXIED`                 |      | `false`                    | Pasar por el proxy de Cloudflare (nube naranja)         |
| `CF_INTERVAL`                |      | `300`                      | Intervalo entre comprobaciones (segundos)               |
| `CF_CREATE_IF_MISSING`       |      | `true`                     | Crear el registro si no existe                          |
| `CF_IP_PROVIDERS`            |      | `ipify, icanhazip`         | Proveedores de IP (texto plano, separados por coma)     |
| `CF_STATE_FILE`              |      | `/data/last_ip`            | Ruta del cache de la última IP                          |
| `METRICS_ADDR`               |      | `0.0.0.0:8080`             | Dirección del servidor HTTP `/metrics` + `/healthz`     |
| `TZ`                         |      | `Europe/Madrid`            | Zona horaria para los logs                              |

---

## 📈 Observabilidad

El servicio expone métricas en `GET /metrics` (formato Prometheus) y un health
check en `GET /healthz` — ambos en `METRICS_ADDR` (por defecto `:8080`). Modelo
**pull**: Prometheus scrapea `/metrics` (no se usa Pushgateway).

Métricas principales:

| Métrica                                            | Tipo    | Descripción                               |
| -------------------------------------------------- | ------- | ----------------------------------------- |
| `cloudflare_ddns_build_info{version,arch,domain,…}`| gauge   | Info de build/runtime (constante 1)       |
| `cloudflare_ddns_current_ip_info{ip}`              | gauge   | IP pública actual (como etiqueta)         |
| `cloudflare_ddns_last_run_timestamp_seconds`       | gauge   | Última comprobación (Unix)                |
| `cloudflare_ddns_last_success_timestamp_seconds`   | gauge   | Última comprobación correcta              |
| `cloudflare_ddns_last_update_timestamp_seconds`    | gauge   | Última escritura de DNS                   |
| `cloudflare_ddns_checks_total`                     | counter | Comprobaciones (ciclos)                   |
| `cloudflare_ddns_updates_total`                    | counter | Escrituras de DNS                         |
| `cloudflare_ddns_api_calls_total`                  | counter | Llamadas a la API de Cloudflare           |
| `cloudflare_ddns_errors_total{stage}`              | counter | Errores por etapa (`ip/lookup/update/create`) |

### Stacks `infra/`

Siguen el estándar de [`pi-infra`](https://github.com/Negri234279/pi-infra)
(patrón `apps/_template`): la app trae **solo su propio Prometheus**, que entra
en la red `monitoring` para que el **Grafana central** lo consulte. Logs
(vía el Alloy del core → Loki), Grafana, blackbox y Alertmanager son del core.

```
infra/
├── Dockerfile       # imagen de la app (multi-arch, cargo-zigbuild)
├── observability/   # dashboard, datasource y reglas de alerta (fuente única)
├── dev/             # app + Prometheus + Grafana + blackbox (para probar en local)
└── prod/            # app + Prometheus (se sincroniza a pi-infra; sin Grafana)
```

Detalle completo (puertos, servicios, despliegue) en [`infra/README.md`](./infra/README.md).

**Dev (local):**

```bash
docker compose -f infra/dev/docker-compose.yml up -d --build
# Grafana  → http://127.0.0.1:13010   (dashboard "Cloudflare DDNS · Overview")
# Prometheus → http://127.0.0.1:19091
# Métricas app → http://127.0.0.1:18080/metrics
docker compose -f infra/dev/docker-compose.yml down -v   # limpiar
```

> En dev se incluye un blackbox-exporter propio para que el panel de sonda
> `/healthz` tenga datos; en prod esa sonda la hace el blackbox del core.

### Sync a `pi-infra`

El workflow [`sync-pi-infra.yml`](./.github/workflows/sync-pi-infra.yml) abre una
PR automática al repo `pi-infra` cuando cambia `infra/prod/**` o
`infra/observability/**`, espejando (contrato en
[`scripts/sync-pi-infra.sh`](./scripts/sync-pi-infra.sh)):

```
infra/prod/                        → apps/cloudflare-ddns/
infra/observability/ (sin grafana) → apps/cloudflare-ddns/observability/
dashboards                         → core/grafana/dashboards/cloudflare-ddns/
datasource                         → core/grafana/provisioning/datasources/cloudflare-ddns.yml
```

> Requiere el secret de repo `PI_INFRA_SYNC_TOKEN` (PAT con `contents:write` +
> `pull-requests:write` sobre `pi-infra`).

---

## 🏗️ Desarrollo

Compilar y ejecutar localmente (requiere Rust):

```bash
cargo run
```

Construir la imagen Docker para tu arquitectura (el `Dockerfile` vive en `infra/`;
el contexto sigue siendo la raíz del repo):

```bash
docker build -f infra/Dockerfile -t cloudflare-ddns .
```

Construir multi‑arch (como en CI):

```bash
docker buildx build -f infra/Dockerfile --platform linux/amd64,linux/arm/v7,linux/arm64 -t cloudflare-ddns .
```

> La imagen cross‑compila con [`cargo-zigbuild`](https://github.com/rust-cross/cargo-zigbuild), por lo que el compilador Rust **no** se ejecuta bajo emulación QEMU (builds mucho más rápidos).

---

## 🔄 CI/CD

GitHub Actions se encarga de:

* Versionado automático con **semantic-release**
* Creación de **GitHub Releases**
* Build **multi‑arch** con Docker Buildx
* Push automático a Docker Hub y GHCR

Cada `push` a `main` genera una nueva versión si los commits lo requieren.

---

## 🔐 Seguridad

* Contenedor ejecutado como **usuario no root**
* El token de Cloudflare nunca se guarda en la imagen
* Uso exclusivo de HTTPS y la API oficial (TLS vía rustls)

---

## 👤 Autor

**Negrii** — [https://github.com/Negri234279](https://github.com/Negri234279)

## 📄 Licencia

MIT License

## ⭐ Contribuciones

Pull Requests y sugerencias son bienvenidas 🙌 Si este proyecto te resulta útil, deja una ⭐ en GitHub.
