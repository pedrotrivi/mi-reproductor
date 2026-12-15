# Nebula

Reproductor de escritorio personal para Windows. Sirve para ver en el PC las copias que ya tienes: archivos en local o enlaces de tu propia nube.

No incluye películas, series ni ningún otro contenido. No es un catálogo de descargas ni una herramienta para obtener obras sin licencia.

## Uso previsto

- Reproducir archivos que tú guardas en el equipo.
- Reproducir copias legales que tú tienes alojadas en servicios en la nube.
- Organizar tu biblioteca con metadatos públicos (fichas, carátulas) cuando tú indicas el título.

El programa no aloja, no distribuye y no facilita obras protegidas. Quien lo usa es el responsable de tener derecho a reproducir cada archivo o enlace que abra.

## Qué no es

- No es un servicio de piratería.
- No comparte una biblioteca de terceros.
- No sustituye la compra, el alquiler ni la suscripción de un título.

## Requisitos

- Windows
- [Node.js](https://nodejs.org/)
- [Rust](https://rustup.rs/)

## Desarrollo

```powershell
npm install
npm run setup:lib
npm run tauri dev
```

Las claves de servicios (nube, fichas) se configuran en la app, en este equipo. No forman parte del repositorio. Si hace falta un `.env` solo en desarrollo, parte de `.env.example` y no lo subas.
