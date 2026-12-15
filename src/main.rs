//! Servidor HTTP de webhooks de Meta para la automatización de
//! comentarios de Reox Lab.
//!
//! Escucha en el puerto configurado (defecto 8095), pensado para vivir en
//! SAL-9000 detrás del túnel de Cloudflare. Rutas:
//! - `GET /webhook`: handshake de verificación de Meta.
//! - `POST /webhook`: eventos de comentarios, con firma verificada.
//! - `GET /salud`: estado simple para monitoreo.

use automatizacion_comentarios::config::Config;
use automatizacion_comentarios::dm::EnviadorGraph;
use automatizacion_comentarios::leads::Leads;
use automatizacion_comentarios::proceso::procesar_webhook;
use automatizacion_comentarios::webhook::{firma_valida, verificar_handshake};
use tiny_http::{Header, Method, Request, Response, Server};

/// Extrae un parámetro de la query de una URL.
///
/// Parámetros: la URL completa (`/webhook?hub.mode=subscribe&...`) y el
/// nombre del parámetro. Devuelve su valor sin decodificar porcentajes
/// (los valores de Meta aquí son simples) o `None` si no viene.
fn parametro_query(url: &str, nombre: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    for par in query.split('&') {
        if let Some((clave, valor)) = par.split_once('=') {
            if clave == nombre {
                return Some(valor.to_string());
            }
        }
    }
    None
}

/// Lee el valor de una cabecera HTTP por nombre, sin importar mayúsculas.
///
/// Parámetros: la petición y el nombre de la cabecera. Devuelve el valor
/// como texto o `None` si la cabecera no viene.
fn cabecera(peticion: &Request, nombre: &str) -> Option<String> {
    peticion
        .headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(nombre))
        .map(|h| h.value.as_str().to_string())
}

/// Responde texto plano con el código indicado.
///
/// Parámetros: la petición, el código HTTP y el cuerpo. Consume la
/// petición; los errores al responder se ignoran porque el cliente ya
/// se fue.
fn responder(peticion: Request, codigo: u16, cuerpo: &str) {
    let respuesta = Response::from_string(cuerpo)
        .with_status_code(codigo)
        .with_header(
            Header::from_bytes(&b"Content-Type"[..], &b"text/plain; charset=utf-8"[..])
                .expect("cabecera fija válida"),
        );
    let _ = peticion.respond(respuesta);
}

/// Atiende una petición HTTP según su método y ruta.
///
/// Parámetros: configuración, almacén de leads y la petición entrante.
/// El handshake GET devuelve el challenge solo con token correcto; el
/// POST exige firma válida antes de procesar; todo lo demás es 404.
fn atender(cfg: &Config, leads: &Leads, mut peticion: Request) {
    let url = peticion.url().to_string();
    let ruta = url.split('?').next().unwrap_or("").to_string();
    match (peticion.method(), ruta.as_str()) {
        (Method::Get, "/salud") => {
            responder(peticion, 200, &format!("ok, {} leads", leads.total()));
        }
        (Method::Get, "/webhook") => {
            let modo = parametro_query(&url, "hub.mode");
            let token = parametro_query(&url, "hub.verify_token");
            let challenge = parametro_query(&url, "hub.challenge");
            match verificar_handshake(
                modo.as_deref(),
                token.as_deref(),
                challenge.as_deref(),
                &cfg.verify_token,
            ) {
                Some(challenge) => responder(peticion, 200, &challenge),
                None => responder(peticion, 403, "verificación rechazada"),
            }
        }
        (Method::Post, "/webhook") => {
            let firma = cabecera(&peticion, "X-Hub-Signature-256");
            let mut cuerpo = Vec::new();
            if peticion.as_reader().read_to_end(&mut cuerpo).is_err() {
                responder(peticion, 400, "cuerpo ilegible");
                return;
            }
            if !firma_valida(firma.as_deref(), &cuerpo, &cfg.app_secret) {
                responder(peticion, 403, "firma inválida");
                return;
            }
            match serde_json::from_slice::<serde_json::Value>(&cuerpo) {
                Ok(json) => {
                    let resumen = procesar_webhook(cfg, leads, &EnviadorGraph, &json);
                    println!(
                        "webhook: {} comentarios, {} con palabra clave, {} DM enviados, {} errores, {} duplicados",
                        resumen.comentarios,
                        resumen.con_palabra_clave,
                        resumen.enviados,
                        resumen.errores,
                        resumen.duplicados
                    );
                    responder(peticion, 200, "recibido");
                }
                Err(_) => responder(peticion, 400, "JSON inválido"),
            }
        }
        _ => responder(peticion, 404, "no encontrado"),
    }
}

/// Punto de entrada: carga configuración, abre la base y sirve webhooks.
///
/// Falla en voz alta al arrancar si falta configuración obligatoria o el
/// puerto está ocupado; una vez sirviendo, atiende peticiones en serie
/// (el volumen de comentarios no necesita concurrencia).
fn main() {
    let cfg = match Config::desde_entorno() {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("configuración incompleta: {e}");
            std::process::exit(1);
        }
    };
    let leads = match Leads::abrir(&cfg.db_path) {
        Ok(leads) => leads,
        Err(e) => {
            eprintln!("no se pudo abrir la base de leads: {e}");
            std::process::exit(1);
        }
    };
    let servidor = match Server::http(("0.0.0.0", cfg.puerto)) {
        Ok(servidor) => servidor,
        Err(e) => {
            eprintln!("no se pudo escuchar en el puerto {}: {e}", cfg.puerto);
            std::process::exit(1);
        }
    };
    println!(
        "automatizacion-comentarios escuchando en :{} (palabra clave: {})",
        cfg.puerto, cfg.palabra_clave
    );
    for peticion in servidor.incoming_requests() {
        atender(&cfg, &leads, peticion);
    }
}
