//! Whether a response's final origin is the registry's own, given both
//! origins already read from their URLs: https or not, lowercase host, port.
//! The same origin, or the same host moved up from http to https (ports 80
//! to 443, or the same explicit port); never https down to http, another
//! host or another port.

pub(super) fn same_origin(final_https: bool, final_host: &[u8], final_port: u16, base_https: bool, base_host: &[u8], base_port: u16) -> bool {
    final_host == base_host
        && ((final_https == base_https && final_port == base_port)
            || (!base_https && final_https && (final_port == base_port || (base_port == 80 && final_port == 443))))
}
