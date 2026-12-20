//! Where a URB goes: a nonzero endpoint is a bulk or interrupt transfer; on
//! endpoint 0 the three requests that change the device's state go to the
//! backend's own calls, as Linux's usbip-host does, and every other control
//! request to its generic control call.

/// Where `Session::dispatch` sends a URB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// A bulk or interrupt transfer on a nonzero endpoint.
    Transfer,
    /// SET_CONFIGURATION, with this configuration value.
    SetConfiguration(u8),
    /// SET_INTERFACE: this interface, this alternate setting.
    SetInterface(u8, u8),
    /// CLEAR_FEATURE(ENDPOINT_HALT) on this endpoint address.
    ClearHalt(u8),
    /// Any other control request.
    Control,
}

/// The route of a URB on endpoint `ep` whose setup packet holds these
/// fields (only read on endpoint 0).
pub(super) fn route(ep: u8, request_type: u8, request: u8, value: u16, index: u16) -> Route {
    if ep != 0 {
        return Route::Transfer;
    }
    match (request_type, request) {
        (0x00, 9) => Route::SetConfiguration(value as u8),
        (0x01, 11) => Route::SetInterface(index as u8, value as u8),
        (0x02, 1) if value == 0 => Route::ClearHalt(index as u8),
        _ => Route::Control,
    }
}
