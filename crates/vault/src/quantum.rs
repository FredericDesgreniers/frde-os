use alloc::{boxed::Box, vec::Vec};
use ml_kem::{kem::Decapsulate, ml_kem_768::Ciphertext, DecapsulationKey768, KeyExport, Seed};
use rustls::{
    crypto::{ActiveKeyExchange, SharedSecret, SupportedKxGroup},
    Error, NamedGroup, PeerMisbehaved, ProtocolVersion,
};

// WHY: browsers use this too. It joins the usual X25519 with ML-KEM, so what is recorded today stays closed as long
// as either of them holds, also to a quantum computer later.
#[derive(Debug)]
pub struct Hybrid {
    pub x25519: &'static dyn SupportedKxGroup,
}

impl SupportedKxGroup for Hybrid {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        let mut seed = Seed::default();
        getrandom::fill(&mut seed).map_err(|_| Error::FailedToGetRandomBytes)?;
        let lattice = DecapsulationKey768::from_seed(seed);
        let classic = self.x25519.start()?;
        let public = [&lattice.encapsulation_key().to_bytes()[..], classic.pub_key()].concat();
        Ok(Box::new(Started { lattice, classic, public }))
    }
    fn name(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }
    fn usable_for_version(&self, version: ProtocolVersion) -> bool {
        version == ProtocolVersion::TLSv1_3
    }
}

struct Started {
    lattice: DecapsulationKey768,
    classic: Box<dyn ActiveKeyExchange>,
    public: Vec<u8>,
}

impl ActiveKeyExchange for Started {
    fn complete(self: Box<Self>, theirs: &[u8]) -> Result<SharedSecret, Error> {
        let bad = || Error::from(PeerMisbehaved::InvalidKeyShare);
        let (sealed, point) = theirs.split_at_checked(size_of::<Ciphertext>()).ok_or_else(bad)?;
        let sealed = Ciphertext::try_from(sealed).map_err(|_| bad())?;
        let classic = self.classic.complete(point)?;
        let lattice = self.lattice.decapsulate(&sealed);
        Ok([&lattice[..], classic.secret_bytes()].concat().into())
    }
    // WHY: a site that doesn't know ML-KEM can take this half at once, instead of asking for it first.
    fn hybrid_component(&self) -> Option<(NamedGroup, &[u8])> {
        Some((self.classic.group(), self.classic.pub_key()))
    }
    fn complete_hybrid_component(self: Box<Self>, theirs: &[u8]) -> Result<SharedSecret, Error> {
        self.classic.complete(theirs)
    }
    fn pub_key(&self) -> &[u8] {
        &self.public
    }
    fn group(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }
}
