//! Cliente de humo de la etapa 09, completamente escrito en Rust.
//! Realiza bind de wl_compositor v1, crea wl_surface y wl_region,
//! ejecuta un commit vacío y destruye ambos objetos.

use std::{env, error::Error};
use wayland_client::{
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_compositor, wl_region, wl_registry, wl_surface},
    Connection, Dispatch, QueueHandle,
};

#[derive(Default)]
struct Estado;

// registry_queue_init necesita un manejador para cambios en el registro.
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Estado {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // La prueba no necesita reaccionar a cambios posteriores del registro.
    }
}

// wl_compositor y wl_region no generan eventos; los de wl_surface
// no intervienen en esta prueba con un commit sin buffer.
wayland_client::delegate_noop!(Estado: wl_compositor::WlCompositor);
wayland_client::delegate_noop!(Estado: wl_region::WlRegion);
wayland_client::delegate_noop!(Estado: ignore wl_surface::WlSurface);

fn main() -> Result<(), Box<dyn Error>> {
    let socket = env::args().nth(1).ok_or(
        "Uso: cliente wayland-N  (nombre de socket anunciado por wayland-09)"
    )?;

    // Antes de iniciar bibliotecas/eventos/hilos, seleccionamos el servidor.
    env::set_var("WAYLAND_DISPLAY", &socket);
    let conn = Connection::connect_to_env()?;
    let (globals, mut cola) = registry_queue_init::<Estado>(&conn)?;
    let qh = cola.handle();
    let mut estado = Estado;

    // Nuestro servidor anuncia exclusivamente wl_compositor versión 1.
    let compositor: wl_compositor::WlCompositor =
        globals.bind(&qh, 1..=1, ())?;

    let superficie = compositor.create_surface(&qh, ());
    let region = compositor.create_region(&qh, ());

    region.add(0, 0, 100, 100);
    superficie.set_opaque_region(Some(&region));
    superficie.damage(0, 0, 100, 100);
    superficie.commit();

    // La respuesta al sync confirma que el servidor procesó lo anterior.
    cola.roundtrip(&mut estado)?;

    superficie.destroy();
    region.destroy();
    cola.roundtrip(&mut estado)?;

    println!("OK: Rust -> wl_compositor -> wl_surface -> commit -> destroy en {socket}");
    Ok(())
}
