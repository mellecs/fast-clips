//! Espacio en internet del usuario (compatible con S3: Cloudflare R2, Backblaze,
//! AWS, MinIO…) donde se suben los clips que elija para tener un enlace público.

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use rusty_s3::{Bucket, Credentials, S3Action, UrlStyle};
use serde::{Deserialize, Serialize};
use ureq::{Agent, SendBody, http::Response};

use crate::{connection::random_token, t};

/// Lo que dura la firma de cada petición: las subidas deben empezar en ese tiempo.
const SIGNED_FOR: Duration = Duration::from_secs(900);
/// Límite de S3 para subir un archivo de una vez.
const MAX_BYTES: u64 = 5 * 1024 * 1024 * 1024;

/// Vive en su propio archivo, aparte de los ajustes, porque contiene una clave.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cloud {
    /// Dirección S3 con el nombre del espacio: `https://….com/mis-clips`.
    pub address: String,
    /// Desde dónde puede verlo cualquiera: `https://pub-….r2.dev`.
    pub public_url: String,
    pub access_key: String,
    pub secret_key: String,
}

/// Un clip ya subido.
pub struct Online {
    /// Enlace para compartir.
    pub url: String,
    /// Dirección S3 del archivo, para poder borrarlo.
    pub object: String,
}

impl Cloud {
    pub fn load(path: &Path) -> Result<Option<Self>> {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text)
                .map(Some)
                // El error de TOML enseña la línea, y podría ser la de la clave.
                .map_err(|_| anyhow::anyhow!("{} no es válido", path.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("no se puede leer {}", path.display())),
        }
    }

    /// Solo el usuario puede leerlo.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temporary = path.with_extension("toml.new");
        let _ = fs::remove_file(&temporary); // Así se crea siempre con los permisos de aquí.
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(&temporary)
            .and_then(|mut file| {
                file.write_all(toml::to_string(self).unwrap_or_default().as_bytes())
            })
            .and_then(|()| fs::rename(&temporary, path))
            .with_context(|| t!("no se puede guardar {}", "cannot save {}", path.display()))
    }

    /// Quita espacios y barras sobrantes de lo que se haya pegado.
    pub fn tidy(mut self) -> Self {
        for address in [&mut self.address, &mut self.public_url] {
            let text = address.trim().trim_end_matches('/');
            *address = if text.is_empty() || text.contains("://") {
                text.into()
            } else {
                format!("https://{text}")
            };
        }
        for key in [&mut self.access_key, &mut self.secret_key] {
            *key = key.trim().into();
        }
        self
    }

    fn bucket(&self) -> Result<Bucket> {
        let invalid = || {
            t!(
                "la dirección S3 debe acabar en el nombre del espacio: https://….com/mis-clips",
                "the S3 address must end with the bucket name: https://….com/my-clips"
            )
        };
        let (endpoint, name) = self.address.rsplit_once('/').with_context(invalid)?;
        ensure!(
            endpoint.contains("://") && !endpoint.ends_with('/') && !name.is_empty(),
            invalid()
        );
        let endpoint: url::Url = endpoint.parse().ok().with_context(invalid)?;
        let region = region(endpoint.host_str().unwrap_or_default());
        Bucket::new(endpoint, UrlStyle::Path, name.to_owned(), region)
            .ok()
            .with_context(invalid)
    }

    fn credentials(&self) -> Credentials {
        Credentials::new(self.access_key.clone(), self.secret_key.clone())
    }

    /// Prueba completa: subir un archivo diminuto, abrirlo como lo haría
    /// cualquiera y borrarlo.
    pub fn check(&self) -> Result<()> {
        ensure!(
            self.public_url.starts_with("https://") || self.public_url.starts_with("http://"),
            t!(
                "falta la dirección pública",
                "the public address is missing"
            )
        );
        ensure!(
            !self.access_key.is_empty() && !self.secret_key.is_empty(),
            t!("faltan las claves", "the keys are missing")
        );
        let content = random_token();
        let name = format!("prueba-{}.txt", random_token());
        self.put(
            &name,
            "text/plain",
            content.len() as u64,
            io::Cursor::new(content.clone()),
        )?;
        let seen = agent(5)
            .get(format!("{}/{name}", self.public_url))
            .call()
            .ok()
            .filter(|r| r.status().is_success())
            .and_then(|mut r| r.body_mut().with_config().limit(4096).read_to_string().ok());
        // Se borra antes de juzgar el resultado, para no dejar restos.
        self.remove(&self.object(&name))?;
        ensure!(
            seen.as_deref() == Some(&content),
            t!(
                "se sube bien, pero la dirección pública no lo enseña: revisa que sea la de ese espacio y que el acceso público esté activado",
                "uploading works, but the public address does not show the file: check that it belongs to that bucket and that public access is on"
            )
        );
        Ok(())
    }

    /// Sube el clip con un nombre imposible de adivinar. `progress` recibe los
    /// bytes enviados y puede cancelar devolviendo `false`.
    pub fn upload(
        &self,
        clip: &Path,
        progress: impl FnMut(u64, u64) -> bool + Send + 'static,
    ) -> Result<Online> {
        let file = File::open(clip)
            .with_context(|| t!("no se puede abrir el clip", "the clip cannot be opened"))?;
        let total = file.metadata()?.len();
        ensure!(
            total <= MAX_BYTES,
            t!("el clip pasa de 5 GB", "the clip is larger than 5 GB")
        );
        let name = format!("{}.mp4", random_token());
        let reader = Progress {
            file: file.take(total),
            sent: 0,
            total,
            progress,
        };
        self.put(&name, "video/mp4", total, reader)?;
        Ok(Online {
            url: format!("{}/{name}", self.public_url),
            object: self.object(&name),
        })
    }

    fn object(&self, name: &str) -> String {
        format!("{}/{name}", self.address)
    }

    /// Si un archivo subido está en este espacio, y no en otro que se usó antes.
    pub fn owns(&self, object: &str) -> bool {
        self.name_of(object).is_some()
    }

    fn name_of<'a>(&self, object: &'a str) -> Option<&'a str> {
        object
            .strip_prefix(&self.address)?
            .strip_prefix('/')
            .filter(|name| !name.is_empty() && !name.contains('/'))
    }

    fn put(
        &self,
        name: &str,
        kind: &str,
        length: u64,
        body: impl Read + Send + 'static,
    ) -> Result<()> {
        let bucket = self.bucket()?;
        let credentials = self.credentials();
        let url = bucket.put_object(Some(&credentials), name).sign(SIGNED_FOR);
        let response = agent(0)
            .put(url.as_str())
            .header("content-type", kind)
            .header("content-length", length)
            // Sin copias intermedias: al borrarlo deja de verse enseguida.
            .header("cache-control", "no-cache")
            .send(SendBody::from_owned_reader(body))
            .map_err(offline)?;
        accepted(response)
    }

    /// Borra un archivo subido. No falla si ya no estaba.
    pub fn remove(&self, object: &str) -> Result<()> {
        let name = self.name_of(object).with_context(|| {
            t!(
                "ese clip está en otro espacio de internet, no en el configurado ahora",
                "that clip is in another online bucket, not the one set up now"
            )
        })?;
        let bucket = self.bucket()?;
        let credentials = self.credentials();
        let url = bucket
            .delete_object(Some(&credentials), name)
            .sign(SIGNED_FOR);
        let response = agent(0).delete(url.as_str()).call().map_err(offline)?;
        if response.status() == 404 {
            return Ok(());
        }
        accepted(response)
    }
}

/// Cada proveedor la escribe en su dirección (`s3.eu-west-1.amazonaws.com`);
/// Cloudflare no usa regiones.
fn region(host: &str) -> String {
    let parts: Vec<_> = host.split('.').collect();
    match parts.as_slice() {
        [.., "r2", "cloudflarestorage", "com"] => "auto".into(),
        ["s3", region, _, _, ..] => (*region).into(),
        _ => "us-east-1".into(),
    }
}

/// Las peticiones firmadas no siguen redirecciones: la firma no valdría allí.
fn agent(redirects: u32) -> Agent {
    // Sin límite total, porque una subida lenta es válida; sí si se queda parada.
    Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(redirects)
        .max_redirects_will_error(false)
        .user_agent("")
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_write(Some(Duration::from_secs(60)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_recv_body(Some(Duration::from_secs(30)))
        .build()
        .new_agent()
}

/// No incluye la dirección pedida: lleva la firma.
fn offline(error: ureq::Error) -> anyhow::Error {
    anyhow::anyhow!(t!(
        "no se pudo conectar con tu espacio de internet ({})",
        "could not connect to your online bucket ({})",
        error
    ))
}

fn accepted(mut response: Response<ureq::Body>) -> Result<()> {
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(16 * 1024)
        .read_to_string()
        .unwrap_or_default();
    let code = body
        .split_once("<Code>")
        .and_then(|(_, rest)| rest.split_once("</Code>"))
        .map_or("", |(code, _)| code);
    match code {
        "InvalidAccessKeyId" | "SignatureDoesNotMatch" | "Unauthorized" => bail!(t!(
            "las claves no son correctas",
            "the keys are not correct"
        )),
        "AccessDenied" => bail!(t!(
            "esas claves no tienen permiso para escribir y borrar en ese espacio",
            "those keys are not allowed to write and delete in that bucket"
        )),
        "PermanentRedirect" | "TemporaryRedirect" | "AuthorizationHeaderMalformed" => bail!(t!(
            "ese espacio está en otra región: usa la dirección S3 de la suya",
            "that bucket is in another region: use the S3 address of its own"
        )),
        "NoSuchBucket" => bail!(t!("ese espacio no existe", "that bucket does not exist")),
        "RequestTimeTooSkewed" => bail!(t!(
            "la hora de este equipo no es correcta",
            "this computer's clock is wrong"
        )),
        _ => bail!(t!(
            "el servicio respondió {} {}",
            "the service answered {} {}",
            status.as_u16(),
            code
        )),
    }
}

struct Progress<F> {
    file: io::Take<File>,
    sent: u64,
    total: u64,
    progress: F,
}

impl<F: FnMut(u64, u64) -> bool> Read for Progress<F> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.file.read(buffer)?;
        self.sent += count as u64;
        if !(self.progress)(self.sent, self.total) {
            return Err(io::Error::other(t!("subida cancelada", "upload cancelled")));
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cloud(address: &str) -> Cloud {
        Cloud {
            address: address.into(),
            public_url: " pub-1.r2.dev/ ".into(),
            access_key: " id ".into(),
            secret_key: "secreta".into(),
        }
        .tidy()
    }

    #[test]
    fn tidies_what_is_pasted() {
        let cloud = cloud(" cuenta.r2.cloudflarestorage.com/clips/ ");
        assert_eq!(
            cloud.address,
            "https://cuenta.r2.cloudflarestorage.com/clips"
        );
        assert_eq!(cloud.public_url, "https://pub-1.r2.dev");
        assert_eq!(cloud.access_key, "id");
        let bucket = cloud.bucket().unwrap();
        assert_eq!((bucket.name(), bucket.region()), ("clips", "auto"));
    }

    #[test]
    fn needs_a_bucket_name() {
        assert!(
            cloud("https://cuenta.r2.cloudflarestorage.com")
                .bucket()
                .is_err()
        );
        assert!(cloud("").bucket().is_err());
    }

    #[test]
    fn finds_the_region() {
        assert_eq!(region("s3.eu-west-1.amazonaws.com"), "eu-west-1");
        assert_eq!(region("s3.us-west-004.backblazeb2.com"), "us-west-004");
        assert_eq!(region("a.eu.r2.cloudflarestorage.com"), "auto");
        assert_eq!(region("localhost"), "us-east-1");
    }

    #[test]
    fn only_removes_from_its_own_bucket() {
        let cloud = cloud("https://a.com/clips");
        assert!(cloud.owns("https://a.com/clips/x.mp4"));
        assert!(!cloud.owns("https://a.com/clips-viejos/x.mp4"));
        assert!(!cloud.owns("https://b.com/clips/x.mp4"));
        assert!(!cloud.owns("https://a.com/clips/"));
    }

    #[test]
    fn is_saved_privately() {
        let path =
            std::env::temp_dir().join(format!("fast-clip-cloud-{}.toml", std::process::id()));
        assert!(Cloud::load(&path).unwrap().is_none());
        let cloud = cloud("https://a.com/clips");
        cloud.save(&path).unwrap();
        cloud.save(&path).unwrap();
        let loaded = Cloud::load(&path).unwrap();
        #[cfg(unix)]
        let mode =
            std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&path).unwrap().permissions());
        fs::remove_file(&path).unwrap();
        assert!(loaded == Some(cloud));
        #[cfg(unix)]
        assert_eq!(mode & 0o777, 0o600);
    }
}
