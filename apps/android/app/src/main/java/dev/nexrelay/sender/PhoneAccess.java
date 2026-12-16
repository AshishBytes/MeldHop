package dev.nexrelay.sender;

/** Read from the authenticated listener's own database. */
final class PhoneAccess {
    final boolean status, notifications, contacts, calls;

    PhoneAccess(boolean status, boolean notifications, boolean contacts, boolean calls) {
        this.status = status;
        this.notifications = notifications;
        this.contacts = contacts;
        this.calls = calls;
    }

    boolean any() { return status || notifications || contacts || calls; }

    boolean stillAllowed(PhoneAccess current) {
        return (!status || current.status) && (!notifications || current.notifications)
            && (!contacts || current.contacts) && (!calls || current.calls);
    }
}
