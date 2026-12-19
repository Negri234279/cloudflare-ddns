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
* ✅ Métricas opcionales para **Prometheus Pushgateway**
* ✅ Logs con **fecha y hora local** (configurable con `TZ`)
* ✅ Usuario **no root** (mejor seguridad)
* ✅ **HEALTHCHECK** integrado (heartbeat de liveness) y **etiquetas OCI** (versión, revisión, fecha…)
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

### 2️⃣ `docker-compose.yml`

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

volumes:
  ddns-state:
```

---

### 3️⃣ Levantar el servicio

```bash
docker compose up -d
docker logs -f cloudflare-ddns
```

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
| `TZ`                         |      | `Europe/Madrid`            | Zona horaria para los logs                              |
| `PROMETHEUS_PUSHGATEWAY_URL` |      | — (desactivado)            | URL del Pushgateway; si se define, activa las métricas  |
| `PROMETHEUS_JOB`             |      | `cloudflare-ddns`          | Etiqueta `job` de las métricas                          |
| `PROMETHEUS_INSTANCE`        |      | hostname                   | Etiqueta `instance` de las métricas                     |

---

## 📈 Métricas (Prometheus Pushgateway)

Si defines `PROMETHEUS_PUSHGATEWAY_URL`, tras cada comprobación se envían:

| Métrica                                         | Descripción                                   |
| ----------------------------------------------- | --------------------------------------------- |
| `cloudflare_ddns_up`                            | `1` si la última ejecución fue correcta       |
| `cloudflare_ddns_last_run_timestamp_seconds`    | Timestamp Unix de la última ejecución         |
| `cloudflare_ddns_record_updated`                | `1` si se escribió un cambio en esta ejecución|

---

## 🏗️ Desarrollo

Compilar y ejecutar localmente (requiere Rust):

```bash
cargo run
```

Construir la imagen Docker para tu arquitectura:

```bash
docker build -t cloudflare-ddns .
```

Construir multi‑arch (como en CI):

```bash
docker buildx build --platform linux/amd64,linux/arm/v7,linux/arm64 -t cloudflare-ddns .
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
