//! Verificación del webhook de Meta: handshake GET y firma de los POST.

use hmac::{Hmac, Mac};
use sha2::Sha256;

/// Alias del HMAC-SHA256 que usa Meta en `X-Hub-Signature-256`.
type HmacSha256 = Hmac<Sha256>;

/// Responde al handshake de verificación que Meta hace al registrar el
/// webhook (GET con `hub.mode`, `hub.verify_token` y `hub.challenge`).
///
/// Parámetros: los tres valores de la query y el token que configuramos.
/// Devuelve `Some(challenge)` solo si el modo es `subscribe` y el token
/// coincide; en cualquier otro caso `None` (el servidor responde 403).
pub fn verificar_handshake(
    modo: Option<&str>,
    token_recibido: Option<&str>,
    challenge: Option<&str>,
    token_esperado: &str,
) -> Option<String> {
    if modo == Some("subscribe") && token_recibido == Some(token_esperado) {
        challenge.map(|c| c.to_string())
    } else {
        None
    }
}

/// Compara dos cadenas en tiempo constante para no filtrar la firma
/// esperada por temporización.
///
/// Parámetros: las dos cadenas en bytes. Devuelve `true` solo si son
/// idénticas; longitudes distintas devuelven `false` de inmediato (la
/// longitud de una firma hex no es secreta).
fn iguales_en_tiempo_constante(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diferencia = 0u8;
    for i in 0..a.len() {
        diferencia |= a[i] ^ b[i];
    }
    diferencia == 0
}

/// Verifica la firma `X-Hub-Signature-256` de un POST de Meta.
///
/// Parámetros: `firma` tal como llegó en la cabecera (formato
/// `sha256=<hex>`), `cuerpo` crudo sin tocar y `app_secret` de la app.
/// Devuelve `true` solo si el HMAC-SHA256 del cuerpo coincide. Sin firma,
/// con formato distinto o con secreto vacío devuelve `false`: nunca se
/// procesa un webhook sin verificar.
pub fn firma_valida(firma: Option<&str>, cuerpo: &[u8], app_secret: &str) -> bool {
    let Some(hex_recibido) = firma.and_then(|f| f.strip_prefix("sha256=")) else {
        return false;
    };
    if app_secret.is_empty() {
        return false;
    }
    let mut mac = HmacSha256::new_from_slice(app_secret.as_bytes())
        .expect("HMAC acepta llaves de cualquier longitud");
    mac.update(cuerpo);
    let esperado = hex::codificar(&mac.finalize().into_bytes());
    iguales_en_tiempo_constante(esperado.as_bytes(), hex_recibido.as_bytes())
}

/// Codificación hexadecimal mínima, para no traer otra dependencia.
mod hex {
    /// Codifica bytes como hexadecimal en minúsculas.
    ///
    /// Parámetro: los bytes a codificar. Devuelve el texto hex, dos
    /// caracteres por byte, como lo manda Meta en la firma.
    pub fn codificar(bytes: &[u8]) -> String {
        let mut salida = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            salida.push_str(&format!("{b:02x}"));
        }
        salida
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Calcula la firma que mandaría Meta para un cuerpo y secreto dados.
    ///
    /// Solo para las pruebas: reproduce el HMAC-SHA256 y lo formatea como
    /// la cabecera real `sha256=<hex>`.
    fn firmar(cuerpo: &[u8], secreto: &str) -> String {
        let mut mac = HmacSha256::new_from_slice(secreto.as_bytes()).unwrap();
        mac.update(cuerpo);
        format!("sha256={}", hex::codificar(&mac.finalize().into_bytes()))
    }

    /// El handshake devuelve el challenge solo con modo y token correctos.
    #[test]
    fn handshake_correcto_e_incorrecto() {
        assert_eq!(
            verificar_handshake(Some("subscribe"), Some("tok"), Some("123"), "tok"),
            Some("123".to_string())
        );
        assert_eq!(
            verificar_handshake(Some("subscribe"), Some("malo"), Some("123"), "tok"),
            None
        );
        assert_eq!(
            verificar_handshake(Some("otro"), Some("tok"), Some("123"), "tok"),
            None
        );
    }

    /// La firma válida pasa; cuerpo alterado, secreto distinto o firma
    /// ausente no pasan.
    #[test]
    fn firma_valida_e_invalida() {
        let cuerpo = br#"{"object":"instagram"}"#;
        let firma = firmar(cuerpo, "secreto-de-prueba");
        assert!(firma_valida(Some(&firma), cuerpo, "secreto-de-prueba"));
        assert!(!firma_valida(
            Some(&firma),
            b"otro cuerpo",
            "secreto-de-prueba"
        ));
        assert!(!firma_valida(Some(&firma), cuerpo, "otro-secreto"));
        assert!(!firma_valida(None, cuerpo, "secreto-de-prueba"));
        assert!(!firma_valida(
            Some("sin-prefijo"),
            cuerpo,
            "secreto-de-prueba"
        ));
    }
}
