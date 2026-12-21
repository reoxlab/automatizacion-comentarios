//! Registro de leads en SQLite, con deduplicación por comentario.

use crate::eventos::Comentario;
use rusqlite::{params, Connection};

/// Estado de un lead tras intentar mandar el DM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoLead {
    /// El DM salió y Meta lo aceptó.
    Enviado,
    /// El DM falló; el detalle queda en la columna `detalle`.
    Error,
}

impl EstadoLead {
    /// Nombre corto y estable para guardar en la base de datos.
    ///
    /// Devuelve «enviado» o «error»; no cambiar sin migrar la tabla.
    pub fn nombre(&self) -> &'static str {
        match self {
            EstadoLead::Enviado => "enviado",
            EstadoLead::Error => "error",
        }
    }
}

/// Almacén de leads sobre una conexión SQLite.
pub struct Leads {
    /// Conexión abierta; un solo hilo la usa (el servidor es síncrono).
    conexion: Connection,
}

impl Leads {
    /// Abre (o crea) la base de leads y asegura la tabla.
    ///
    /// Parámetro: ruta del archivo SQLite, o `:memory:` en pruebas.
    /// Devuelve el almacén listo o el error de SQLite como texto.
    pub fn abrir(ruta: &str) -> Result<Leads, String> {
        let conexion = Connection::open(ruta).map_err(|e| e.to_string())?;
        conexion
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS leads (
                    id INTEGER PRIMARY KEY,
                    plataforma TEXT NOT NULL,
                    comentario_id TEXT NOT NULL,
                    usuario_id TEXT NOT NULL,
                    usuario_nombre TEXT,
                    texto TEXT NOT NULL,
                    palabra_clave TEXT NOT NULL,
                    estado TEXT NOT NULL,
                    detalle TEXT,
                    creado_en TEXT NOT NULL DEFAULT (datetime('now')),
                    UNIQUE(plataforma, comentario_id)
                );",
            )
            .map_err(|e| e.to_string())?;
        Ok(Leads { conexion })
    }

    /// Dice si ese comentario ya fue procesado antes.
    ///
    /// Parámetro: el comentario recibido. Devuelve `true` si ya existe un
    /// lead con su plataforma e id: los reintentos de webhook de Meta no
    /// deben mandar un segundo DM.
    pub fn ya_procesado(&self, comentario: &Comentario) -> bool {
        self.conexion
            .query_row(
                "SELECT COUNT(*) FROM leads WHERE plataforma = ?1 AND comentario_id = ?2",
                params![comentario.plataforma.nombre(), comentario.comentario_id],
                |fila| fila.get::<_, i64>(0),
            )
            .map(|n| n > 0)
            .unwrap_or(false)
    }

    /// Registra el resultado de procesar un comentario con palabra clave.
    ///
    /// Parámetros: el comentario, la palabra clave que disparó, el estado
    /// del envío y un detalle opcional (el error, si lo hubo). La
    /// restricción UNIQUE hace la operación idempotente: registrar dos
    /// veces el mismo comentario no crea duplicados ni falla.
    pub fn registrar(
        &self,
        comentario: &Comentario,
        palabra_clave: &str,
        estado: EstadoLead,
        detalle: Option<&str>,
    ) -> Result<(), String> {
        self.conexion
            .execute(
                "INSERT OR IGNORE INTO leads
                 (plataforma, comentario_id, usuario_id, usuario_nombre,
                  texto, palabra_clave, estado, detalle)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    comentario.plataforma.nombre(),
                    comentario.comentario_id,
                    comentario.usuario_id,
                    comentario.usuario_nombre,
                    comentario.texto,
                    palabra_clave,
                    estado.nombre(),
                    detalle,
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Cuenta los leads registrados, para el endpoint de salud y pruebas.
    ///
    /// Devuelve el total de filas de la tabla `leads`.
    pub fn total(&self) -> i64 {
        self.conexion
            .query_row("SELECT COUNT(*) FROM leads", [], |fila| fila.get(0))
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::eventos::Plataforma;

    /// Comentario de prueba de Instagram.
    ///
    /// Parámetro: id del comentario. Devuelve un comentario completo con
    /// la palabra clave en el texto.
    fn comentario(id: &str) -> Comentario {
        Comentario {
            plataforma: Plataforma::Instagram,
            comentario_id: id.to_string(),
            usuario_id: "999".into(),
            usuario_nombre: Some("curiosa".into()),
            texto: "RECURSO".into(),
        }
    }

    /// Registrar dos veces el mismo comentario crea un solo lead y la
    /// deduplicación lo detecta antes del segundo envío.
    #[test]
    fn deduplica_por_comentario() {
        let leads = Leads::abrir(":memory:").unwrap();
        let c = comentario("18001");
        assert!(!leads.ya_procesado(&c));
        leads
            .registrar(&c, "RECURSO", EstadoLead::Enviado, None)
            .unwrap();
        assert!(leads.ya_procesado(&c));
        leads
            .registrar(&c, "RECURSO", EstadoLead::Enviado, None)
            .unwrap();
        assert_eq!(leads.total(), 1);
    }

    /// Comentarios distintos sí crean leads distintos.
    #[test]
    fn comentarios_distintos_suman() {
        let leads = Leads::abrir(":memory:").unwrap();
        leads
            .registrar(&comentario("1"), "RECURSO", EstadoLead::Enviado, None)
            .unwrap();
        leads
            .registrar(
                &comentario("2"),
                "RECURSO",
                EstadoLead::Error,
                Some("falló"),
            )
            .unwrap();
        assert_eq!(leads.total(), 2);
    }
}
