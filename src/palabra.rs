//! Detección de la palabra clave en el texto de un comentario.

/// Normaliza un texto para comparar: minúsculas y sin acentos.
///
/// Parámetro: el texto original. Devuelve el texto normalizado; `ñ` se
/// conserva como `ñ` porque es letra distinta, no una `n` acentuada.
fn normalizar(texto: &str) -> String {
    texto
        .chars()
        .map(|c| {
            let minuscula = c.to_lowercase().next().unwrap_or(c);
            match minuscula {
                'á' | 'à' | 'ä' | 'â' => 'a',
                'é' | 'è' | 'ë' | 'ê' => 'e',
                'í' | 'ì' | 'ï' | 'î' => 'i',
                'ó' | 'ò' | 'ö' | 'ô' => 'o',
                'ú' | 'ù' | 'ü' | 'û' => 'u',
                otro => otro,
            }
        })
        .collect()
}

/// Dice si el comentario contiene la palabra clave como palabra completa.
///
/// Parámetros: `texto` del comentario y `palabra_clave` configurada. La
/// comparación ignora mayúsculas y acentos, y exige que la clave sea una
/// palabra entera: «RECURSO» dispara con «¡recurso!» pero no con
/// «recursos» ni dentro de otra palabra. Devuelve `false` si la clave
/// está vacía, para no disparar con todo.
pub fn contiene_palabra_clave(texto: &str, palabra_clave: &str) -> bool {
    let clave = normalizar(palabra_clave.trim());
    if clave.is_empty() {
        return false;
    }
    normalizar(texto)
        .split(|c: char| !c.is_alphanumeric() && c != 'ñ')
        .any(|palabra| palabra == clave)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// La clave dispara con mayúsculas, acentos y signos alrededor.
    #[test]
    fn dispara_con_variantes() {
        assert!(contiene_palabra_clave("RECURSO", "RECURSO"));
        assert!(contiene_palabra_clave(
            "¡quiero el recurso, por favor!",
            "RECURSO"
        ));
        assert!(contiene_palabra_clave("Guía", "GUIA"));
        assert!(contiene_palabra_clave("guia", "GUÍA"));
    }

    /// La clave no dispara como subcadena ni con clave vacía.
    #[test]
    fn no_dispara_como_subcadena() {
        assert!(!contiene_palabra_clave("muchos recursos", "RECURSO"));
        assert!(!contiene_palabra_clave("antirecurso", "RECURSO"));
        assert!(!contiene_palabra_clave("cualquier cosa", ""));
        assert!(!contiene_palabra_clave("", "RECURSO"));
    }
}
