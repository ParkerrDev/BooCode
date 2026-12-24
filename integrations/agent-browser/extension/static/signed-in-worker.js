// Give the signed-in workspace a distinct service worker registration.
// A native port can otherwise keep a previous worker alive across updates.
import "./background.js";
