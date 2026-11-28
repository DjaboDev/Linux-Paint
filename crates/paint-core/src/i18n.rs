use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Pt,
    En,
}

static DETECTED_LANG: OnceLock<Language> = OnceLock::new();

pub fn detect_language_from_env() -> Language {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                continue;
            }
            return language_from_locale(trimmed);
        }
    }
    Language::En
}

pub fn language_from_locale(locale: &str) -> Language {
    let lower = locale.to_ascii_lowercase();
    if lower.starts_with("pt") {
        Language::Pt
    } else {
        Language::En
    }
}

pub fn current_language() -> Language {
    *DETECTED_LANG.get_or_init(detect_language_from_env)
}

/// Translates an English or Portuguese UI string into the current system language.
pub fn tr(key: &str) -> String {
    tr_for(key, current_language())
}

pub fn tr_for(key: &str, lang: Language) -> String {
    for &(pt, en) in PAIRS {
        if key == pt || key == en {
            return match lang {
                Language::Pt => pt.to_string(),
                Language::En => en.to_string(),
            };
        }
    }
    key.to_string()
}

/// (Portuguese, English) translation table covering the editor and cutout dialog.
const PAIRS: &[(&str, &str)] = &[
    ("Arquivo", "File"),
    ("Editar", "Edit"),
    ("Imagem", "Image"),
    ("Exibir", "View"),
    ("Texto", "Text"),
    ("Ajuda", "Help"),
    ("Início", "Home"),
    ("Sem título", "Untitled"),
    ("Novo", "New"),
    ("Novo (transparente)", "New (Transparent)"),
    ("Abrir…", "Open…"),
    ("Abrir imagem", "Open image"),
    ("Salvar", "Save"),
    ("Salvar (Ctrl+S)", "Save (Ctrl+S)"),
    ("Salvar como…", "Save as…"),
    ("Salvar imagem", "Save image"),
    ("Imprimir…", "Print…"),
    ("Imagens recentes", "Recent pictures"),
    ("Nenhuma imagem recente", "No recent pictures"),
    ("Limpar lista", "Clear list"),
    ("Fechar janela", "Close window"),
    ("Sair", "Quit"),
    ("Menu principal", "Main menu"),
    ("Tema do sistema", "System theme"),
    ("Modo escuro", "Dark mode"),
    ("Modo claro", "Light mode"),
    ("Sobre o Linux Paint", "About Linux Paint"),
    ("Desfazer", "Undo"),
    ("Desfazer (Ctrl+Z)", "Undo (Ctrl+Z)"),
    ("Refazer", "Redo"),
    ("Refazer (Ctrl+Y)", "Redo (Ctrl+Y)"),
    ("Colar", "Paste"),
    ("Colar de…", "Paste from…"),
    ("Colar de uma imagem", "Paste from image"),
    ("Recortar", "Cut"),
    ("Copiar", "Copy"),
    ("Selecionar", "Select"),
    ("Selecionar tudo", "Select all"),
    ("Desselecionar", "Deselect"),
    ("Inverter seleção", "Invert selection"),
    ("Seleção transparente", "Transparent selection"),
    ("Seleção retangular", "Rectangular selection"),
    ("Seleção livre", "Free-form selection"),
    ("Excluir", "Delete"),
    ("Cortar", "Crop"),
    ("Redimensionar…", "Resize…"),
    ("Redimensionar", "Resize"),
    ("Redimensionar imagem", "Resize image"),
    ("Tamanho da tela…", "Canvas size…"),
    ("Tamanho da tela", "Canvas size"),
    ("Girar", "Rotate"),
    ("Girar 90° no sentido horário", "Rotate clockwise 90°"),
    ("Girar 180°", "Rotate 180°"),
    ("Girar 90° no sentido anti-horário", "Rotate counterclockwise 90°"),
    ("Espelhar horizontalmente", "Flip horizontal"),
    ("Espelhar verticalmente", "Flip vertical"),
    ("Inverter cores", "Invert colors"),
    ("Limpar imagem", "Clear image"),
    ("Limpar para transparente", "Clear to transparent"),
    ("Área de transferência", "Clipboard"),
    ("Ferramentas", "Tools"),
    ("Pincéis", "Brushes"),
    ("Formas", "Shapes"),
    ("Espessura", "Width"),
    ("Cores", "Colors"),
    ("Recorte", "Cutout"),
    ("Fonte", "Font"),
    ("Segundo plano", "Background"),
    ("Contorno", "Outline"),
    ("Preenchimento", "Fill"),
    ("Cor 1", "Color 1"),
    ("Cor 2", "Color 2"),
    ("Editar cores", "Edit colors"),
    ("Editar cores…", "Edit colors…"),
    ("Remover fundo", "Remove background"),
    ("Pincel Redondo", "Round brush"),
    ("Pincel Quadrado", "Square brush"),
    ("Aerógrafo", "Airbrush"),
    ("Redonda", "Round"),
    ("Quadrada", "Square"),
    ("Espessura do traço", "Stroke width"),
    ("Tamanho personalizado (px):", "Custom size (px):"),
    ("Dureza / Transição da borda:", "Edge hardness / falloff:"),
    ("Lápis", "Pencil"),
    ("Pincel", "Brush"),
    ("Balde", "Bucket"),
    ("Borracha", "Eraser"),
    ("Conta-gotas", "Picker"),
    ("Lupa", "Magnifier"),
    ("Linha", "Line"),
    ("Curva", "Curve"),
    ("Elipse", "Ellipse"),
    ("Retângulo", "Rectangle"),
    ("Arredondado", "Rounded"),
    ("Polígono", "Polygon"),
    ("Triângulo", "Triangle"),
    ("Triângulo retângulo", "Right triangle"),
    ("Trapézio", "Trapezoid"),
    ("Losango", "Diamond"),
    ("Pentágono", "Pentagon"),
    ("Hexágono", "Hexagon"),
    ("Seta para a direita", "Right arrow"),
    ("Seta para a esquerda", "Left arrow"),
    ("Seta para cima", "Up arrow"),
    ("Seta para baixo", "Down arrow"),
    ("Estrela de 4 pontas", "4-point star"),
    ("Estrela de 5 pontas", "5-point star"),
    ("Estrela de 6 pontas", "6-point star"),
    ("Balão de fala", "Speech bubble"),
    ("Balão oval", "Oval callout"),
    ("Nuvem", "Cloud callout"),
    ("Sem contorno", "No outline"),
    ("Linha sólida", "Solid line"),
    ("Linha pontilhada", "Dotted line"),
    ("Linha tracejada", "Dashed line"),
    ("Traço e ponto", "Dash-dot line"),
    ("Sem preenchimento", "No fill"),
    ("Cor sólida", "Solid color"),
    ("Ampliar", "Zoom in"),
    ("Reduzir", "Zoom out"),
    ("Tamanho real", "Actual size"),
    ("Ajustar à janela", "Fit to window"),
    ("Exibir ou ocultar", "Show or hide"),
    ("Réguas", "Rulers"),
    ("Linhas de grade (400%+)", "Gridlines (400%+)"),
    ("Barra de status", "Status bar"),
    ("Aparência", "Appearance"),
    ("Suavizar bordas", "Antialiasing"),
    ("Tela cheia", "Full screen"),
    ("Atalhos de teclado…", "Keyboard shortcuts…"),
    ("Atalhos de teclado", "Keyboard shortcuts"),
    ("Aplicar texto", "Apply text"),
    ("Opaco", "Opaque"),
    ("Transparente", "Transparent"),
    ("Transparente (alfa 0)", "Transparent (Alpha 0)"),
    ("Negrito", "Bold"),
    ("Itálico", "Italic"),
    ("Sublinhado", "Underline"),
    ("Tachado", "Strikethrough"),
    ("Manter proporção", "Maintain aspect ratio"),
    ("Largura (px)", "Width (px)"),
    ("Altura (px)", "Height (px)"),
    ("Imagem não salva", "Unsaved image"),
    ("Salvar alterações antes de continuar?", "Save changes before continuing?"),
    ("Descartar alterações", "Discard changes"),
    ("Cancelar", "Cancel"),
    ("Continuar", "Continue"),
    ("Aplicar", "Apply"),
    ("Fechar", "Close"),
    ("Formato sem transparência", "Format without transparency"),
    (
        "Este formato removerá a transparência, colocando um fundo branco. Continuar? Use Salvar como PNG para manter o recorte.",
        "This format replaces transparency with white. Continue? Save as PNG to preserve the cutout.",
    ),
    (
        "Fundo removido. Salve em PNG para preservar a transparência. Ctrl+Z desfaz o recorte.",
        "Background removed. Save as PNG to preserve transparency. Ctrl+Z undoes the cutout.",
    ),
    ("Imagem muito grande", "Image too large"),
    ("O tamanho máximo é 32 megapixels.", "Maximum image size is 32 megapixels."),
    ("Não foi possível abrir", "Cannot open"),
    ("Não foi possível salvar", "Cannot save"),
    (
        "A área de transferência não contém imagem legível.",
        "Clipboard contains no readable image.",
    ),
    ("Detectar pelas bordas", "Detect from edges"),
    ("Detectar com IA", "Detect with AI"),
    ("Baixar modelo IA", "Download AI model"),
    ("Refinar com marcações", "Refine with markings"),
    ("Desfazer ajuste", "Undo adjustment"),
    ("Recomeçar", "Reset"),
    ("Ver original", "Show original"),
    ("Seleção mágica", "Magic selection"),
    ("Manter", "Keep"),
    ("Apagar", "Remove"),
    ("Tolerância", "Tolerance"),
    ("Área conectada", "Connected region"),
    ("Pincel (px)", "Brush (px)"),
    ("Mostrar marcações", "Show markings"),
    ("Transparência", "Transparency"),
    ("Branco", "White"),
    ("Escuro", "Dark"),
    ("Zoom 100% / Ajustar", "Zoom 100% / Fit"),
    ("Reduzir halo", "Reduce halo"),
    ("Suavizar borda", "Feather edge"),
    ("Expandir / retrair", "Expand / contract"),
    ("Aplicar recorte", "Apply cutout"),
    (
        "1. Detecte o fundo ou clique nele com a seleção mágica.  2. Corrija com Manter / Apagar.  3. Revise e aplique.",
        "1. Detect the background or click it with magic selection.  2. Correct with Keep / Remove.  3. Review and apply.",
    ),
    (
        "A imagem original só será alterada ao clicar em Aplicar.",
        "The original image changes only when you click Apply.",
    ),
    (
        "Baixando modelo local (~220 MB). Depois do download, suas imagens são processadas neste computador.",
        "Downloading local model (~220 MB). After download, images are processed on this computer.",
    ),
    (
        "Processando localmente… você pode cancelar sem alterar a imagem.",
        "Processing locally… you can cancel without changing the image.",
    ),
    (
        "Modelo pronto. Clique em Detectar com IA para criar a prévia.",
        "Model ready. Click Detect with AI to create a preview.",
    ),
    (
        "Cancelando… aguardando a tarefa local terminar.",
        "Cancelling… waiting for the local task to finish.",
    ),
    (
        "Prévia pronta. Confira em fundo branco e escuro; marque Manter / Apagar para corrigir e use Refinar.",
        "Preview ready. Check white and dark backgrounds; mark Keep / Remove, then use Refine.",
    ),
    (
        "Editor de imagens nativo em Rust e GTK4, com adaptação automática ao desktop Linux.",
        "Native Linux image editor built in Rust and GTK4, adapting automatically to your desktop environment.",
    ),
    ("Opacidade", "Opacity"),
    ("Cores básicas", "Basic colors"),
    ("Atual", "Current"),
    ("Nova cor", "New color"),
    ("Abrir no GitHub", "Open on GitHub"),
    (
        "Rápido, leve e 100% local — suporte nativo a Wayland/X11, temas adaptativos e remoção de fundo com IA BiRefNet.",
        "Fast, lightweight and 100% local — native Wayland/X11, adaptive desktop themes, and local BiRefNet AI cutout.",
    ),
    (
        "Inspirado em ClassicPaint • Licença MIT • Independente da Microsoft",
        "Inspired by ClassicPaint • MIT License • Independent of Microsoft",
    ),
    ("Arraste a borda para mover", "Drag border to move"),
    ("Opções de seleção", "Selection options"),
    ("Estilo de pincel", "Brush style"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_selection_matches_pt_and_en_fallback() {
        assert_eq!(language_from_locale("pt_BR.UTF-8"), Language::Pt);
        assert_eq!(language_from_locale("en_US.UTF-8"), Language::En);
        assert_eq!(language_from_locale("de_DE.UTF-8"), Language::En);
        assert_eq!(tr_for("Open…", Language::Pt), "Abrir…");
        assert_eq!(tr_for("Abrir…", Language::En), "Open…");
        assert_eq!(tr_for("Opaque", Language::Pt), "Opaco");
        assert_eq!(tr_for("Remove background", Language::Pt), "Remover fundo");
    }
}
