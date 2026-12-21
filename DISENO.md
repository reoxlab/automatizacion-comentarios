# Diseño — Automatización de comentarios Reox Lab

Aprobada por Francisco el 2026-12-15: «Sí, construye la automatización de
comentarios», «En Rust, como todo lo de SAL-9000». Reel de referencia:
`~/workspace/reel-2338149456761468-notas.md` (solo la segunda mitad: la
captación; nada de copiar virales reescritos).

## Objetivo

Cuando alguien comenta una **palabra clave** configurable en un reel de
Instagram @reoxlab o en una publicación de la Página de Facebook «Reox Lab»,
el sistema le manda un **mensaje directo automático** con un recurso
(enlace) y **registra el lead** en SQLite. Todo por la API oficial de Meta,
respetando la ventana de 24 h y las políticas antispam.

## Arquitectura

Un solo binario Rust, sin runtime pesado, pensado para vivir en SAL-9000
(Orange Pi 5 Pro ARM, 16 GB) detrás del túnel de Cloudflare:

```
Instagram / Facebook (Meta)
        │  webhook HTTPS (comentarios)
        ▼
Cloudflare Tunnel ──► SAL-9000: automatizacion-comentarios (Rust, :8095)
                          │  1. verifica firma X-Hub-Signature-256
                          │  2. detecta la palabra clave
                          │  3. deduplica por comentario (SQLite)
                          │  4. manda el DM por Graph API
                          ▼
                      SQLite (leads)        Graph API de Meta (DM)
```

Dependencias mínimas y justificadas (el resto es std):

- `tiny_http`: servidor HTTP síncrono pequeño; no necesitamos async para
  unos pocos webhooks por minuto.
- `serde` + `serde_json`: parsear el JSON de Meta sin escribir un parser.
- `hmac` + `sha2`: verificar la firma `X-Hub-Signature-256`.
- `rusqlite` (bundled): leads en SQLite sin depender de librerías del sistema.
- `ureq` (rustls): POST HTTPS a la Graph API sin OpenSSL del sistema.

## Flujo

1. **Verificación del webhook (GET):** Meta manda `hub.mode=subscribe`,
   `hub.verify_token` y `hub.challenge`. Si el token coincide con
   `META_VERIFY_TOKEN`, se devuelve el challenge tal cual; si no, 403.
2. **Evento de comentario (POST):** se verifica la firma
   `X-Hub-Signature-256` (HMAC-SHA256 del cuerpo crudo con el app secret).
   Firma inválida → 403 y no se procesa nada.
3. **Extracción:** se aceptan los dos formatos de Meta:
   - Facebook (Página): `object=page`, `entry[].changes[]` con
     `field=feed`, `value.item=comment`, `value.verb=add`,
     `value.message`, `value.from.id`, `value.comment_id`.
   - Instagram: `object=instagram`, `entry[].changes[]` con
     `field=comments`, `value.text`, `value.from.id`,
     `value.from.username`, `value.id` (id del comentario).
4. **Palabra clave:** comparación insensible a mayúsculas y acentos, como
   palabra completa (no subcadena). Configurable con `PALABRA_CLAVE`.
5. **Deduplicación:** la tabla `leads` tiene `UNIQUE(plataforma,
   comentario_id)`; un reintento de webhook de Meta no manda dos DM.
6. **DM (respuesta privada al comentario):**
   - Facebook: `POST /{version}/{comment_id}/private_replies` con el token
     de la Página.
   - Instagram: `POST /{version}/{ig_user_id}/messages` con
     `recipient: {comment_id}` y el token de la cuenta.
   El texto sale de `MENSAJE_DM` con `{recurso}` sustituido por
   `RECURSO_URL`.
7. **Registro:** cada lead queda en SQLite con plataforma, usuario,
   comentario, palabra clave, estado (`enviado` / `error`) y fecha. La
   captura de correo es el paso siguiente (el recurso puede pedirlo en su
   página; la lista viviría en Resend, que ya tenemos).

## Configuración (variables de entorno, nunca en el repo)

| Variable | Qué es |
|---|---|
| `PUERTO` | Puerto HTTP local (defecto 8095) |
| `META_VERIFY_TOKEN` | Token que inventamos para verificar el webhook |
| `META_APP_SECRET` | Secreto de la app de Meta (verifica la firma) |
| `META_PAGE_TOKEN` | Token de acceso de la Página de Facebook |
| `META_IG_TOKEN` | Token de acceso de la cuenta de Instagram |
| `META_IG_USER_ID` | Id numérico de la cuenta IG (17841465558630602) |
| `PALABRA_CLAVE` | Palabra que dispara el DM (defecto `RECURSO`) |
| `RECURSO_URL` | Enlace que se manda en el DM |
| `MENSAJE_DM` | Plantilla del DM; `{recurso}` se sustituye |
| `DB_PATH` | Ruta del SQLite de leads |
| `GRAPH_VERSION` | Versión de Graph API (defecto `v21.0`) |

Ejemplo sin secretos en `config.example.env`. En SAL-9000 irán en un
`.env` con modo 600 fuera del repo, como el resto de servicios.

## Lo que debe hacer Francisco en Meta for Developers

Esto no lo puedo hacer yo: requiere su sesión y su aprobación.

1. Crear una app en developers.facebook.com (tipo «Business») asociada al
   portfolio de Reox Lab, o usar una existente si la hay.
2. Añadir los productos **Webhooks**, **Messenger** e **Instagram**.
3. Permisos a solicitar (revisión de app de Meta para acceso avanzado):
   - `pages_messaging` (mandar el DM como la Página),
   - `pages_read_engagement` y `pages_manage_metadata` (webhooks de la Página),
   - `instagram_manage_comments` (recibir comentarios de IG),
   - `instagram_manage_messages` (responder por DM en IG),
   - `business_management` si Meta lo pide para el portfolio.
4. Configurar el webhook con la URL pública (túnel de Cloudflare hacia
   SAL-9000) y el `META_VERIFY_TOKEN` que acordemos; suscribir los campos
   `feed` (Página) y `comments` (Instagram).
5. Generar el token de la Página y el de Instagram de larga duración y
   pasármelos por la tarjeta segura a la bóveda, nunca por chat.
6. Decidir la **palabra clave inicial** y el **recurso** (p. ej. una guía
   PDF o la página de un repo) que irá en el DM.

Mientras la app no pase la revisión, Meta solo entrega webhooks de
cuentas con rol en la app (modo desarrollo): sirve para probar con su
propia cuenta, no con el público.

## Riesgos y políticas

- **Ventana de 24 h:** fuera de las 24 h desde la interacción del usuario,
  Meta no permite mensajes promocionales. La respuesta privada a un
  comentario es inmediata, así que el flujo normal cumple; no se mandan
  recordatorios posteriores sin que el usuario responda.
- **Antispam:** una sola respuesta por comentario, solo si contiene la
  palabra clave que el propio vídeo anuncia. Nada de DM a quien no lo
  pidió, nada de comprar comentarios.
- **Revisión de app:** sin aprobación de Meta no hay acceso al público;
  los tiempos de revisión son de Meta, no nuestros.
- **Tokens:** caducan y se pueden revocar; el servicio registra el error
  en el lead en vez de reintentar en bucle.
- **Datos personales:** guardamos id de usuario, nombre de usuario de IG
  si viene, comentario y fecha. Mínimo necesario; aviso de privacidad de
  reoxlab.com debe mencionarlo cuando se active.

## Despliegue (documentado, NO ejecutado en esta tanda)

1. Compilar para ARM en Magi o en SAL-9000:
   `cargo build --release` (en SAL-9000 compila nativo; binario chico).
2. Copiar el binario a SAL-9000 por LAN, crear `.env` modo 600 con las
   variables de arriba y un servicio systemd de usuario o contenedor
   mínimo, como el dashboard en Rust.
3. Ruta del túnel de Cloudflare `comentarios.reoxlab.com` → `:8095`
   (la ruta en el panel la crea Francisco o se hace con su sí).
4. Configurar el webhook en la app de Meta y probar con un comentario
   propio antes de anunciarlo en un vídeo.

Nada de esto se activó el 2026-12-15: ni despliegue, ni mensajes reales.

## Despliegue ejecutado 2026-12-15

Aprobado por Francisco («Sí, despliega en SAL-9000 y creo la app de Meta»).
Contenedor `automatizacion-comentarios` en SAL-9000 (`/srv/automatizacion-comentarios`,
imagen `automatizacion-comentarios:0.1.0` compilada nativa ARM64, puerto 8095,
red sky-net, restart unless-stopped, ~1 MiB de RAM). `.env` modo 600 con
palabra clave RECURSO, tokens de Meta vacíos y token de verificación del
webhook generado en el servidor (vive solo en ese `.env`). El secreto de app
es un marcador generado: se sustituye por el real al crear la app de Meta.
Verificado en local: `/salud` 200, handshake con token bueno devuelve el
challenge, token malo 403, POST sin firma 403. Tarjeta en el dashboard Rust
(imagen 1.2.0) y monitor en Vigil. Pendiente: ruta del túnel
`comentarios.reoxlab.com` → :8095 en el panel de Cloudflare (el token de la
API sigue sin poder escribir DNS ni túnel: 403 verificado el 2026-12-15) y
repo Gitea `fpena/automatizacion-comentarios` por navegador.

## Actualización 2026-12-21 — mapa palabra -> repo

Francisco aprobó conectar Meta («pues dale, conecta meta») y que cada
vídeo motive a comentar su palabra para obtener el código en repos
públicos de GitHub (simulación + render; al aprobar el vídeo, `dev` se
promueve a `main`). El servicio ahora acepta `PALABRAS_CLAVE` con
formato `GIRO=url,NEWTON=url,...`: la primera palabra del mapa que
aparezca en el comentario dispara el DM con su enlace; sin mapa se usa
el par clásico `PALABRA_CLAVE`/`RECURSO_URL`.

Estado verificado ese día: contenedor vivo en SAL-9000 (:8095, salud
200, 0 leads), tokens de Página e Instagram vacíos, secreto de app
marcador y `comentarios.reoxlab.com` sin resolver (falta la ruta del
túnel en el panel de Cloudflare; la API sigue 403 para DNS/túnel).
Falta, por navegador con la sesión de Francisco: ruta del túnel
`comentarios.reoxlab.com` -> `http://192.168.1.113:8095`, app de Meta
(Business, portfolio Reox Lab) con Webhooks/Messenger/Instagram,
webhook `https://comentarios.reoxlab.com/webhook` (campos `feed` y
`comments`), permisos `pages_messaging`, `pages_read_engagement`,
`pages_manage_metadata`, `instagram_manage_comments`,
`instagram_manage_messages`, y guardar secreto real + tokens de larga
duración solo en el `.env` 600 de SAL-9000, nunca por chat. Sin
revisión de app aprobada, Meta solo entrega eventos de cuentas con
rol en la app (prueba con cuenta propia).
