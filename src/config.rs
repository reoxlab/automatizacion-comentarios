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
    /// Mapa palabra clave -> enlace, p. ej. GIRO -> repo de GitHub.
    /// Sale de `PALABRAS_CLAVE` con formato `GIRO=url,NEWTON=url`;
    /// si está vacío se usa el par clásico palabra_clave/recurso_url.
    pub recursos: Vec<(String, String)>,
    /// Plantilla del DM; `{recurso}` se sustituye por `recurso_url`.
    pub mensaje_dm: String,
    /// Ruta del archivo SQLite de leads.
    pub db_path: String,
    /// Versión de la Graph API, p. ej. «v21.0».
    pub graph_version: String,
}

/// Parsea el mapa de palabras clave desde `PALABRAS_CLAVE`.
///
/// Parámetro: texto con formato `GIRO=https://...,NEWTON=https://...`.
/// Devuelve los pares (palabra, url) válidos; ignora entradas sin `=`
/// o con alguna parte vacía. La URL puede contener `=` (se parte solo
/// en el primero).
pub fn parsear_recursos(texto: &str) -> Vec<(String, String)> {
    texto
        .split(',')
        .filter_map(|entrada| {
            let (palabra, url) = entrada.trim().split_once('=')?;
            let (palabra, url) = (palabra.trim(), url.trim());
            if palabra.is_empty() || url.is_empty() {
                None
            } else {
                Some((palabra.to_string(), url.to_string()))
            }
        })
        .collect()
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
            recursos: parsear_recursos(&var("PALABRAS_CLAVE", "")),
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
            // Con mapa PALABRAS_CLAVE, RECURSO_URL puede ir vacío.
            if nombre == "RECURSO_URL" && !cfg.recursos.is_empty() {
                continue;
            }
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
        self.texto_dm_para(&self.recurso_url)
    }

    /// Texto del DM para un enlace concreto del mapa de palabras.
    ///
    /// Parámetro: `url` del recurso que corresponde a la palabra que
    /// comentó la persona. Devuelve la plantilla con `{recurso}`
    /// sustituido por esa URL.
    pub fn texto_dm_para(&self, url: &str) -> String {
        self.mensaje_dm.replace("{recurso}", url)
    }

    /// Pares (palabra, url) efectivos que disparan DM.
    ///
    /// Devuelve el mapa `recursos` si está configurado; si no, el par
    /// clásico (palabra_clave, recurso_url) para compatibilidad.
    pub fn pares_clave(&self) -> Vec<(String, String)> {
        if self.recursos.is_empty() {
            vec![(self.palabra_clave.clone(), self.recurso_url.clone())]
        } else {
            self.recursos.clone()
        }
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
            recursos: vec![],
            mensaje_dm: "Aquí va: {recurso}".into(),
            db_path: ":memory:".into(),
            graph_version: "v21.0".into(),
        };
        assert_eq!(cfg.texto_dm(), "Aquí va: https://reoxlab.com/guia");
    }

    /// El mapa PALABRAS_CLAVE se parsea y manda sobre el par clásico.
    #[test]
    fn parsea_mapa_de_palabras() {
        let pares = parsear_recursos(
            "GIRO=https://github.com/reoxlab/dinamica-rotacional, NEWTON=https://github.com/reoxlab/leyes-newton, basura, =https://x, VACIA=",
        );
        assert_eq!(pares.len(), 2);
        assert_eq!(pares[0].0, "GIRO");
        assert_eq!(pares[1].1, "https://github.com/reoxlab/leyes-newton");
        assert!(parsear_recursos("").is_empty());
    }
}
