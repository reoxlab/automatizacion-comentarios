//! Configuración del servicio desde variables de entorno.
//!
//! Ningún secreto vive en el repo: tokens y secretos llegan por el
//! entorno (en SAL-9000, un `.env` modo 600 fuera del repo).

/// Configuración completa del servicio.
#[derive(Debug, Clone)]
pub struct Config {
    /// Puerto HTTP local donde escucha el servidor de webhooks.
    pub puerto: u16,
    /// Token que inventamos para que Meta verifique el webhook (GET).
    pub verify_token: String,
    /// Secreto de la app de Meta; verifica la firma de cada POST.
    pub app_secret: String,
    /// Token de acceso de la Página de Facebook (manda el DM en FB).
    pub page_token: String,
    /// Token de acceso de la cuenta de Instagram (manda el DM en IG).
    pub ig_token: String,
    /// Id numérico de la cuenta de Instagram (@reoxlab).
    pub ig_user_id: String,
    /// Palabra clave que dispara el DM, p. ej. «RECURSO».
    pub palabra_clave: String,
    /// Enlace del recurso que se manda en el DM.
    pub recurso_url: String,
    /// Plantilla del DM; `{recurso}` se sustituye por `recurso_url`.
    pub mensaje_dm: String,
    /// Ruta del archivo SQLite de leads.
    pub db_path: String,
    /// Versión de la Graph API, p. ej. «v21.0».
    pub graph_version: String,
}

/// Lee una variable de entorno o devuelve el valor por defecto.
///
/// Parámetros: `nombre` de la variable y `defecto` si no está definida.
/// Devuelve el valor como texto. No falla nunca: los secretos vacíos se
/// detectan en `Config::desde_entorno`.
fn var(nombre: &str, defecto: &str) -> String {
    std::env::var(nombre).unwrap_or_else(|_| defecto.to_string())
}

impl Config {
    /// Construye la configuración desde el entorno del proceso.
    ///
    /// Devuelve `Err` con el nombre de la primera variable obligatoria que
    /// falte o esté vacía, para que el arranque falle en voz alta en vez
    /// de aceptar webhooks sin poder verificarlos ni responder.
    pub fn desde_entorno() -> Result<Config, String> {
        let cfg = Config {
            puerto: var("PUERTO", "8095").parse().unwrap_or(8095),
            verify_token: var("META_VERIFY_TOKEN", ""),
            app_secret: var("META_APP_SECRET", ""),
            page_token: var("META_PAGE_TOKEN", ""),
            ig_token: var("META_IG_TOKEN", ""),
            ig_user_id: var("META_IG_USER_ID", "17841465558630602"),
            palabra_clave: var("PALABRA_CLAVE", "RECURSO"),
            recurso_url: var("RECURSO_URL", ""),
            mensaje_dm: var(
                "MENSAJE_DM",
                "¡Gracias por comentar! Aquí tienes el recurso: {recurso}",
            ),
            db_path: var("DB_PATH", "leads.db"),
            graph_version: var("GRAPH_VERSION", "v21.0"),
        };
        for (nombre, valor) in [
            ("META_VERIFY_TOKEN", &cfg.verify_token),
            ("META_APP_SECRET", &cfg.app_secret),
            ("RECURSO_URL", &cfg.recurso_url),
        ] {
            if valor.is_empty() {
                return Err(format!("falta la variable de entorno {nombre}"));
            }
        }
        Ok(cfg)
    }

    /// Texto final del DM con el recurso ya sustituido.
    ///
    /// Devuelve la plantilla `mensaje_dm` con `{recurso}` reemplazado por
    /// `recurso_url`. Si la plantilla no trae el marcador, se devuelve tal
    /// cual (responsabilidad de quien configura).
    pub fn texto_dm(&self) -> String {
        self.mensaje_dm.replace("{recurso}", &self.recurso_url)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// El DM sustituye el marcador por la URL del recurso.
    #[test]
    fn texto_dm_sustituye_recurso() {
        let cfg = Config {
            puerto: 8095,
            verify_token: "x".into(),
            app_secret: "x".into(),
            page_token: String::new(),
            ig_token: String::new(),
            ig_user_id: "1".into(),
            palabra_clave: "RECURSO".into(),
            recurso_url: "https://reoxlab.com/guia".into(),
            mensaje_dm: "Aquí va: {recurso}".into(),
            db_path: ":memory:".into(),
            graph_version: "v21.0".into(),
        };
        assert_eq!(cfg.texto_dm(), "Aquí va: https://reoxlab.com/guia");
    }
}
