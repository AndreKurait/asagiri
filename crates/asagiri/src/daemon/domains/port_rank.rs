//! How likely a container port is its web page, lower first: a common web
//! port's place in `WEB_PORTS` (80 first), then every port in neither list,
//! and a database, queue or cache port of `NOT_WEB` last of all.

/// Ports web servers usually listen on, most likely first.
const WEB_PORTS: [u16; 14] = [80, 8080, 3000, 8000, 5000, 5173, 4200, 8888, 9000, 8081, 4000, 3001, 15672, 8443];
/// Ports that are surely not a web page: databases, queues, caches.
const NOT_WEB: [u16; 12] = [5432, 3306, 6379, 27017, 5672, 4369, 25672, 9042, 11211, 1433, 1521, 2181];

pub(super) fn port_rank(p: u16) -> usize {
    let mut index = 0;
    while index < WEB_PORTS.len() {
        if WEB_PORTS[index] == p {
            return index;
        }
        index += 1;
    }
    let mut index = 0;
    while index < NOT_WEB.len() {
        if NOT_WEB[index] == p {
            return usize::MAX;
        }
        index += 1;
    }
    WEB_PORTS.len()
}
