# Automatización de comentarios — Reox Lab

Servicio en Rust: cuando alguien comenta la palabra clave en un reel de
Instagram @reoxlab o en la Página de Facebook «Reox Lab», le manda un
mensaje directo con un recurso y registra el lead en SQLite. API oficial
de Meta, ventana de 24 h, una sola respuesta por comentario y solo a
quien comentó la palabra que el vídeo anuncia.

Diseño completo, permisos de Meta y pasos de despliegue en
[`DISENO.md`](DISENO.md).

## Desarrollo

```bash
cargo test            # pruebas: webhook, firma, palabra clave, DM, leads
cargo build --release # binario chico para el servidor
```

Configuración por variables de entorno; ejemplo sin secretos en
`config.example.env`. Ningún token vive en este repo.

## Estado

Construido y probado el 2026-12-15. **No desplegado ni activado**: falta
la app de Meta con sus permisos aprobados, la palabra clave y el recurso
iniciales, y el despliegue en el servidor con su ruta del túnel.
