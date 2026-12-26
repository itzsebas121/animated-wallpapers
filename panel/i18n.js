// English is the source text; Spanish is looked up here. A missing entry falls back to English.
const ES = {
  'Your screens': 'Tus pantallas', 'Library': 'Biblioteca', 'Scenes': 'Escenas', 'My videos': 'Mis videos', 'Favorites': 'Favoritos',
  'Open folder': 'Abrir carpeta', 'Add videos': 'Añadir videos', 'Orientation': 'Orientación', 'Color': 'Color',
  'All': 'Todos', 'Landscape': 'Horizontales', 'Portrait': 'Verticales',
  'Pause when': 'Pausar cuando', 'Playing in full screen': 'Juego a pantalla completa', 'A window covers the screen': 'Una ventana tapa la pantalla',
  'Running on battery': 'El equipo usa la batería', 'Rotate favorites': 'Cambiar entre favoritos', 'Never': 'Nunca',
  '10 min': '10 min', '30 min': '30 min', '1 h': '1 h', 'Startup': 'Inicio', 'Start with Windows': 'Abrir con Windows',
  'Screen': 'Pantalla', 'No wallpaper': 'Sin fondo', 'Animated wallpaper': 'Fondo animado',
  'Remove': 'Quitar', 'Move to the Recycle Bin': 'Enviar a la papelera', 'Remove from favorites': 'Quitar de favoritos', 'Add to favorites': 'Añadir a favoritos',
  'Mark the wallpapers you like with ★. They will appear here and can change on their own.': 'Marca con ★ los fondos que más te gusten. Aparecerán aquí y podrás hacer que cambien solos.',
  'No videos with this orientation.': 'No hay videos con esta orientación.',
  'Add your .mp4 videos and they will appear here. Then click one or drag it onto a screen.': 'Añade tus videos .mp4 y aparecerán aquí. Después pulsa uno o arrástralo a una pantalla.',
  'Windows cannot play this video. Try an H.264 MP4.': 'Windows no puede reproducir este video. Prueba con un MP4 en H.264.',
  'Fit': 'Ajuste', 'Fill': 'Llenar', 'Contain': 'Completo', 'Stretch': 'Estirar', 'Position': 'Encuadre', 'Center': 'Centro', 'Speed': 'Velocidad',
  'Use on every screen': 'Usar este fondo en todas', 'Running': 'En marcha', 'Stopped': 'Detenido', 'Stop': 'Detener', 'Start': 'Iniciar',
  'Mark at least two favorites with ★ so they can change': 'Marca al menos dos favoritos con ★ para que cambien',
  'React to the mouse': 'Reaccionan al ratón', 'Widgets': 'Widgets', 'Clock': 'Reloj', 'CPU and RAM': 'CPU y RAM', 'Music playing': 'Música que suena',
  'Size': 'Tamaño', 'Drag to move': 'Arrastra para mover', 'Drag them on the screen above to move them.': 'Arrástralos sobre la pantalla de arriba para moverlos.',
  'Song title': 'Título de la canción', 'Artist': 'Artista', 'Date': 'Fecha', 'Bars': 'Barras', 'Customize': 'Personalizar', 'Font': 'Letra', 'Default': 'La de siempre',
  'Weight': 'Grosor', 'Light': 'Fina', 'Regular': 'Normal', 'Bold': 'Negrita', 'Alignment': 'Alineación', 'Automatic': 'Automática', 'Hours': 'Horas', 'As in Windows': 'Como en Windows',
  'Seconds': 'Segundos', 'Shadow': 'Sombra', 'Opacity': 'Opacidad',
  // Dock and taskbar
  'Dock and taskbar': 'Dock y barra', 'Dock': 'Dock', 'Windows taskbar': 'Barra de Windows', 'Unchanged': 'Sin cambios',
  'Its icons fade with it. At 100 % Windows draws it as always.': 'Sus iconos se atenúan con ella. Al 100 % queda como siempre.',
  'Show the dock': 'Mostrar el dock', 'A bar with your apps, like the one on a phone or a Mac.': 'Una barra con tus aplicaciones, como la del móvil o la de un Mac.',
  'Add apps': 'Añadir aplicaciones', 'Icons': 'Iconos', 'Spacing': 'Separación', 'Under the mouse': 'Con el ratón encima', 'Zoom': 'Aumento', 'Lift': 'Elevar', 'Nothing': 'Nada',
  'Same shape for all': 'Todos con la misma forma', 'Color behind them': 'Color detrás', 'Names': 'Nombres', 'Mark open apps': 'Marcar las abiertas',
  'Place': 'Lugar', 'Edge': 'Borde', 'Bottom': 'Abajo', 'Top': 'Arriba', 'Left': 'Izquierda', 'Right': 'Derecha', 'Distance from the edge': 'Distancia al borde',
  'Hide': 'Ocultar', 'If a window covers the screen': 'Si una ventana tapa la pantalla', 'Until the mouse gets close': 'Hasta acercar el ratón', 'Background': 'Fondo', 'Corners': 'Esquinas', 'Outline': 'Contorno',
  'Choose a file…': 'Elegir un archivo…', 'Done': 'Listo', 'Search your apps': 'Busca en tus aplicaciones', 'No app with that name.': 'No hay ninguna aplicación con ese nombre.',
  'Reading your apps…': 'Leyendo tus aplicaciones…', 'File Explorer': 'Explorador de archivos',
  // Scenes and palettes
  'Grid': 'Rejilla', 'Tunnel': 'Túnel', 'Code': 'Código', 'Warp': 'Salto', 'City': 'Ciudad', 'Strands': 'Cuerdas', 'Honeycomb': 'Panal',
  'Circuit': 'Circuito', 'Aurora': 'Aurora', 'Lava': 'Lava', 'Contours': 'Relieve', 'Constellation': 'Constelación', 'Equalizer': 'Ecualizador', 'Cubes': 'Cubos',
  'Ripples': 'Ondas', 'Shield': 'Escudo', 'Magnet': 'Imán', 'Black hole': 'Agujero negro', 'Storm': 'Tormenta', 'Comet': 'Cometa',
  'Neon': 'neón', 'Matrix': 'matriz', 'Ember': 'brasa', 'Ice': 'hielo', 'Toxic': 'tóxico', 'Blood': 'sangre', 'Gold': 'oro', 'Abyss': 'abismo',
  'Sunset': 'ocaso', 'Ash': 'ceniza', 'Cherry': 'cereza', 'Cobalt': 'cobalto',
};

// The app sets window.LANG; a regular browser uses its own language.
export const lang = (window.LANG || navigator.language).startsWith('es') ? 'es' : 'en';
export const tr = (text) => (lang === 'es' && ES[text]) || text;

/** Translates the static text and labels of the page. */
export function translatePage() {
  document.documentElement.lang = lang;
  const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    const text = texts.currentNode.data.trim();
    if (text) texts.currentNode.data = tr(text);
  }
  for (const e of document.querySelectorAll('[aria-label]')) e.setAttribute('aria-label', tr(e.getAttribute('aria-label')));
}
