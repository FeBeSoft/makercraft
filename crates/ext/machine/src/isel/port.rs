//! Accès au port de l'IMC4 : octets bruts (les réponses Isel n'ont pas de fin de ligne), port
//! série réel ou émulateur.

use std::io;
use std::time::Duration;

/// Ce dont le pilotage Isel a besoin d'un port.
pub trait IselPort: Send {
    fn describe(&self) -> String;
    /// Écrit tous les octets ; une écriture inachevée est une erreur (trame peut-être tronquée).
    fn write_all(&mut self, data: &[u8]) -> io::Result<()>;
    /// Lecture avec un délai court : `Ok(0)` si rien n'est arrivé.
    fn read_some(&mut self, buf: &mut [u8]) -> io::Result<usize>;
}

/// Délai d'écriture d'une trame : 10 bits par octet au débit du port, plus 100 ms de marge.
/// Le délai court de lecture ne doit jamais couper une écriture (essais du 03/12/2026 : une trame
/// `@0A` de 30 octets met 16 ms à partir à 19 200 bauds).
pub fn write_timeout(len: usize, baud: u32) -> Duration {
    let bits = len as u64 * 10;
    Duration::from_millis(bits * 1000 / u64::from(baud.max(1)) + 1 + 100)
}

#[cfg(feature = "serial")]
pub use serial::SerialIsel;

#[cfg(feature = "serial")]
mod serial {
    use makercraft_langue::{t, tf};
    use std::io::{self, ErrorKind, Read, Write};
    use std::time::Duration;

    use super::{IselPort, write_timeout};

    const READ_TIMEOUT: Duration = Duration::from_millis(5);

    /// Port série de l'IMC4 : 19 200 bauds par défaut (9 600 avec le cavalier H1 1-2), 8N1,
    /// sans contrôle de flux, RTS et DTR au repos.
    pub struct SerialIsel {
        name: String,
        baud: u32,
        port: Box<dyn serialport::SerialPort>,
    }

    impl SerialIsel {
        /// `adapter` : fabricant, produit, VID:PID de l'adaptateur (noté dans le journal des trames).
        pub fn open(name: &str, baud: u32, adapter: &str) -> Result<Self, String> {
            let mut port = serialport::new(name, baud)
                .data_bits(serialport::DataBits::Eight)
                .parity(serialport::Parity::None)
                .stop_bits(serialport::StopBits::One)
                .flow_control(serialport::FlowControl::None)
                .timeout(READ_TIMEOUT)
                .open()
                .map_err(|e| format!("{name} : {e}"))?;
            port.write_request_to_send(false).map_err(|e| format!("RTS : {e}"))?;
            port.write_data_terminal_ready(false).map_err(|e| format!("DTR : {e}"))?;
            let _ = port.clear(serialport::ClearBuffer::All);
            let adapter = if adapter.is_empty() { t!("adaptateur inconnu").to_owned() } else { adapter.to_owned() };
            Ok(Self { name: tf!("{name} à {baud} bauds, 8N1 ({adapter})"), baud, port })
        }
    }

    impl IselPort for SerialIsel {
        fn describe(&self) -> String {
            self.name.clone()
        }

        fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
            self.port.set_timeout(write_timeout(data.len(), self.baud)).map_err(io::Error::other)?;
            let result = self.port.write_all(data).and_then(|()| self.port.flush());
            let restore = self.port.set_timeout(READ_TIMEOUT).map_err(io::Error::other);
            result.and(restore)
        }

        fn read_some(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.port.read(buf) {
                Ok(n) => Ok(n),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => Ok(0),
                Err(e) => Err(e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delai_d_ecriture() {
        assert_eq!(write_timeout(38, 19_200), Duration::from_millis(19 + 1 + 100));
        assert!(write_timeout(38, 9_600) > write_timeout(38, 19_200));
    }
}
