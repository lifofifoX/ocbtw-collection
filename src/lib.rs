use metashrew_support::index_pointer::KeyValuePointer;
use metashrew_support::compat::to_arraybuffer_layout;
use metashrew_support::utils::consensus_decode;

use alkanes_runtime::{
  declare_alkane, message::MessageDispatch, storage::StoragePointer, token::Token,
  runtime::AlkaneResponder
};

use bitcoin::hashes::Hash;
use bitcoin::{Txid, Transaction};

mod panda_ids;
use panda_ids::PANDA_IDS;

mod three;
mod art_scripts;
use three::THREE_JS;
use art_scripts::ART_SCRIPTS;

use alkanes_support::{
  cellpack::Cellpack, id::AlkaneId,
  parcel::{AlkaneTransfer, AlkaneTransferParcel}, response::CallResponse
};

use anyhow::{anyhow, Result};
use std::sync::Arc;

const OCBTW_ORBITAL_TEMPLATE_ID: u128 = 0x14d;
const PANDA_BLOCK: u128 = 0x2;
const ART_BLOCK: u128 = 0x2;
const ART_SUPPLY: u128 = 200;

#[derive(Default)]
pub struct OCBTWCollection(());

impl AlkaneResponder for OCBTWCollection {}

#[derive(MessageDispatch)]
enum OCBTWCollectionMessage {
  #[opcode(0)]
  Initialize,

  #[opcode(3)]
  #[returns(String)]
  GetThreeJs,

  #[opcode(42)]
  PandaToArt,

  #[opcode(69)]
  ArtToPanda,

  #[opcode(99)]
  #[returns(String)]
  GetName,

  #[opcode(100)]
  #[returns(String)]
  GetSymbol,

  #[opcode(101)]
  #[returns(u128)]
  GetTotalSupply,

  #[opcode(102)]
  #[returns(u128)]
  GetOrbitalCount,

  #[opcode(999)]
  #[returns(String)]
  GetAttributes { index: u128 },

  #[opcode(1000)]
  #[returns(Vec<u8>)]
  GetData { index: u128 },

  #[opcode(1001)]
  #[returns(Vec<u8>)]
  GetInstanceAlkaneId { index: u128 },

  #[opcode(1002)]
  #[returns(String)]
  GetInstanceIdentifier { index: u128 },

  #[opcode(2000)]
  #[returns(u128)]
  GetArtPoolCount,

  #[opcode(2001)]
  #[returns(u128)]
  GetPandaPoolCount,

  #[opcode(2002)]
  #[returns(Vec<Vec<u8>>)]
  GetArtPool,

  #[opcode(2003)]
  #[returns(Vec<Vec<u8>>)]
  GetPandaPool,
}

impl Token for OCBTWCollection {
  fn name(&self) -> String {
    return String::from("OCBTW")
  }

  fn symbol(&self) -> String {
    return String::from("ocbtw");
  }
}

impl OCBTWCollection {
  fn initialize(&self) -> Result<CallResponse> {
    self.observe_initialization()?;

    self.set_art_pool_count(0);
    self.set_panda_pool_count(0);
    self.set_instances_count(0);

    let context = self.context()?;
    let response = CallResponse::forward(&context.incoming_alkanes);

    Ok(response)
  }

  fn panda_to_art(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let txid = self.transaction_id()?;

    if self.has_tx_hash(&txid) {
      return Err(anyhow!("Transaction already used for swap"));
    }

    if context.incoming_alkanes.0.len() != 1 {
      return Err(anyhow!("Must send exactly 1 Panda to swap"));
    }

    self.add_tx_hash(&txid)?;

    let alkane = &context.incoming_alkanes.0[0];

    if !self.is_valid_panda(&alkane.id)? {
      return Err(anyhow!("Invalid Panda ID"));
    }

    let art_id = if self.art_pool_count() > 0 {
      self.pop_art_from_pool()?
    } else {
      let next_index = self.instances_count();

      if next_index >= ART_SUPPLY {
        return Err(anyhow!("Maximum OCBTW supply reached"));
      }

      self.generate_art_piece(next_index)?
    };

    self.add_panda_to_pool(&alkane.id)?;
    
    let mut response = CallResponse::default();

    response.alkanes.0.push(AlkaneTransfer {
      id: art_id,
      value: 1u128,
    });

    Ok(response)
  }

  fn art_to_panda(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let txid = self.transaction_id()?;

    if self.has_tx_hash(&txid) {
      return Err(anyhow!("Transaction already used for swap"));
    }

    if context.incoming_alkanes.0.len() != 1 {
      return Err(anyhow!("Must send exactly 1 OCBTW piece to swap"));
    }

    self.add_tx_hash(&txid)?;

    let alkane = &context.incoming_alkanes.0[0];

    if !self.is_valid_art(&alkane.id)? {
      return Err(anyhow!("Invalid OCBTW ID"));
    }

    let panda_id = self.pop_panda_from_pool()?;
    self.add_art_to_pool(&alkane.id)?;

    let mut response = CallResponse::default();

    response.alkanes.0.push(AlkaneTransfer {
      id: panda_id,
      value: 1u128,
    });

    Ok(response)
  }

  fn generate_art_piece(&self, index: u128) -> Result<AlkaneId> {
    if index >= ART_SUPPLY {
      return Err(anyhow!("OCBTW index out of range"));
    }

    let cellpack = Cellpack {
      target: AlkaneId {
        block: 6,
        tx: OCBTW_ORBITAL_TEMPLATE_ID,
      },
      inputs: vec![0x0, index],
    };

    let sequence = self.sequence();
    let response = self.call(&cellpack, &AlkaneTransferParcel::default(), self.fuel())?;

    let orbital_id = AlkaneId {
      block: ART_BLOCK,
      tx: sequence,
    };

    if response.alkanes.0.len() < 1 {
      return Err(anyhow!("OCBTW token not returned with factory"));
    }

    self.add_instance(&orbital_id)?;

    Ok(orbital_id)
  }

  fn is_valid_panda(&self, id: &AlkaneId) -> Result<bool> {
    Ok(id.block == PANDA_BLOCK && PANDA_IDS.contains(&id.tx))
  }

  fn is_valid_art(&self, id: &AlkaneId) -> Result<bool> {
    if id.block != ART_BLOCK {
      return Ok(false);
    }
    
    let count = self.instances_count();

    for i in 0..count {
      if let Ok(instance_id) = self.lookup_instance(i) {
        if instance_id.block == id.block && instance_id.tx == id.tx {
          return Ok(true);
        }
      }
    }

    Ok(false)
  }

  fn get_art_pool_count(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    response.data = self.art_pool_count().to_le_bytes().to_vec();
    Ok(response)
  }

  fn get_panda_pool_count(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    response.data = self.panda_pool_count().to_le_bytes().to_vec();
    Ok(response)
  }

  fn get_art_pool(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    let count = self.art_pool_count();
    let mut art_ids = Vec::new();

    for i in 0..count {
      let instance_id = self.lookup_art_pool_instance(i)?;
      let mut bytes = Vec::with_capacity(32);
      bytes.extend_from_slice(&instance_id.block.to_le_bytes());
      bytes.extend_from_slice(&instance_id.tx.to_le_bytes());
      art_ids.push(bytes);
    }

    let mut flattened = Vec::new();
    for bytes in art_ids {
      flattened.extend(bytes);
    }

    response.data = flattened;
    Ok(response)
  }

  fn get_panda_pool(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    let count = self.panda_pool_count();
    let mut panda_ids = Vec::new();

    for i in 0..count {
      let instance_id = self.lookup_panda_pool_instance(i)?;
      let mut bytes = Vec::with_capacity(32);
      bytes.extend_from_slice(&instance_id.block.to_le_bytes());
      bytes.extend_from_slice(&instance_id.tx.to_le_bytes());
      panda_ids.push(bytes);
    }

    let mut flattened = Vec::new();
    for bytes in panda_ids {
      flattened.extend(bytes);
    }

    response.data = flattened;
    Ok(response)
  }

  fn get_three_js(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    response.data = THREE_JS.as_bytes().to_vec();
    Ok(response)
  }

  fn get_name(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    response.data = self.name().into_bytes();

    Ok(response)
  }

  fn get_symbol(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    response.data = self.symbol().into_bytes();

    Ok(response)
  }

  fn get_total_supply(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    response.data = 1u128.to_le_bytes().to_vec();

    Ok(response)
  }

  fn get_orbital_count(&self) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    response.data = self.instances_count().to_le_bytes().to_vec();

    Ok(response)
  }

  fn get_attributes(&self, index: u128) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    if index >= ART_SUPPLY {
      return Err(anyhow!("OCBTW index out of range"));
    }

    let attributes = format!(r#"{{"id": {}, "type": "generative"}}"#, index);
    response.data = attributes.into_bytes().to_vec();

    Ok(response)
  }

  fn get_data(&self, index: u128) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    if index >= ART_SUPPLY {
      return Err(anyhow!("OCBTW index out of range"));
    }

    let js_code = ART_SCRIPTS[index as usize];
    
    let html = format!(
      r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>⬣ - {}</title>
    <style>
        * {{
            margin: 0;
            padding: 0;
            box-sizing: border-box;
        }}

        body {{
            font-family: 'Inter', -apple-system, BlinkMacSystemFont, sans-serif;
            background: #000000;
            color: #ffffff;
            overflow: hidden;
            height: 100vh;
        }}

        #canvas-container {{
            position: fixed;
            top: 0;
            left: 0;
            width: 100vw;
            height: 100vh;
            z-index: 1;
        }}
    </style>
</head>
<body>
    <div id="canvas-container"></div>

    <script>
{THREE_JS}
    </script>
    <script>
{js_code}
    </script>
</body>
</html>"#,
      index + 1
    );

    response.data = html.into_bytes();
    Ok(response)
  }

  fn instances_pointer(&self) -> StoragePointer {
    StoragePointer::from_keyword("/instances")
  }

  fn instances_count(&self) -> u128 {
    self.instances_pointer().get_value::<u128>()
  }

  fn set_instances_count(&self, count: u128) {
    self.instances_pointer().set_value::<u128>(count);
  }

  fn add_instance(&self, instance_id: &AlkaneId) -> Result<u128> {
    let count = self.instances_count();
    let new_count = count.checked_add(1)
      .ok_or_else(|| anyhow!("instances count overflow"))?;

    let mut bytes = Vec::with_capacity(32);
    bytes.extend_from_slice(&instance_id.block.to_le_bytes());
    bytes.extend_from_slice(&instance_id.tx.to_le_bytes());

    let bytes_vec = new_count.to_le_bytes().to_vec();
    let mut instance_pointer = self.instances_pointer().select(&bytes_vec);
    instance_pointer.set(Arc::new(bytes));
    
    self.set_instances_count(new_count);
    
    Ok(new_count)
  }

  fn lookup_instance(&self, index: u128) -> Result<AlkaneId> {
    // Add 1 to index since instances are stored at 1-based indices
    let storage_index = index + 1;
    let bytes_vec = storage_index.to_le_bytes().to_vec();
    
    let instance_pointer = self.instances_pointer().select(&bytes_vec);
    
    let bytes = instance_pointer.get();
    if bytes.len() != 32 {
      return Err(anyhow!("Invalid instance data length"));
    }

    let block_bytes = &bytes[..16];
    let tx_bytes = &bytes[16..];

    let block = u128::from_le_bytes(block_bytes.try_into().unwrap());
    let tx = u128::from_le_bytes(tx_bytes.try_into().unwrap());

    Ok(AlkaneId { block, tx })
  }

  fn get_instance_alkane_id(&self, index: u128) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    let instance_id = self.lookup_instance(index)?;

    let mut bytes = Vec::with_capacity(32);
    bytes.extend_from_slice(&instance_id.block.to_le_bytes());
    bytes.extend_from_slice(&instance_id.tx.to_le_bytes());

    response.data = bytes;
    Ok(response)
  }

  fn get_instance_identifier(&self, index: u128) -> Result<CallResponse> {
    let context = self.context()?;
    let mut response = CallResponse::forward(&context.incoming_alkanes);

    let instance_id = self.lookup_instance(index)?;
    let instance_str = format!("{}:{}", instance_id.block, instance_id.tx);
    
    response.data = instance_str.into_bytes();
    Ok(response)
  }

  fn art_pool_pointer(&self) -> StoragePointer {
    StoragePointer::from_keyword("/art_pool")
  }

  fn art_pool_count(&self) -> u128 {
    self.art_pool_pointer().get_value::<u128>()
  }

  fn set_art_pool_count(&self, count: u128) {
    self.art_pool_pointer().set_value::<u128>(count);
  }

  fn add_art_to_pool(&self, instance_id: &AlkaneId) -> Result<u128> {
    let count = self.art_pool_count();
    let new_count = count.checked_add(1)
      .ok_or_else(|| anyhow!("art pool count overflow"))?;

    let mut bytes = Vec::with_capacity(32);
    bytes.extend_from_slice(&instance_id.block.to_le_bytes());
    bytes.extend_from_slice(&instance_id.tx.to_le_bytes());

    let bytes_vec = new_count.to_le_bytes().to_vec();
    let mut instance_pointer = self.art_pool_pointer().select(&bytes_vec);
    instance_pointer.set(Arc::new(bytes));
    
    self.set_art_pool_count(new_count);
    
    Ok(new_count)
  }

  fn pop_art_from_pool(&self) -> Result<AlkaneId> {
    let count = self.art_pool_count();
    if count == 0 {
      return Err(anyhow!("No OCBTW pieces available in pool"));
    }

    let new_count = count.checked_sub(1)
      .ok_or_else(|| anyhow!("art pool count underflow"))?;

    let instance_id = self.lookup_art_pool_instance(count - 1)?;
    
    self.set_art_pool_count(new_count);
    
    Ok(instance_id)
  }

  fn lookup_art_pool_instance(&self, index: u128) -> Result<AlkaneId> {
    let bytes_vec = (index + 1).to_le_bytes().to_vec();
    let instance_pointer = self.art_pool_pointer().select(&bytes_vec);
    
    let bytes = instance_pointer.get();
    if bytes.len() != 32 {
      return Err(anyhow!("Invalid OCBTW pool instance data length"));
    }

    let block_bytes = &bytes[..16];
    let tx_bytes = &bytes[16..];

    let block = u128::from_le_bytes(block_bytes.try_into().unwrap());
    let tx = u128::from_le_bytes(tx_bytes.try_into().unwrap());

    Ok(AlkaneId { block, tx })
  }

  fn panda_pool_pointer(&self) -> StoragePointer {
    StoragePointer::from_keyword("/panda_pool")
  }

  fn panda_pool_count(&self) -> u128 {
    self.panda_pool_pointer().get_value::<u128>()
  }

  fn set_panda_pool_count(&self, count: u128) {
    self.panda_pool_pointer().set_value::<u128>(count);
  }

  fn add_panda_to_pool(&self, instance_id: &AlkaneId) -> Result<u128> {
    let count = self.panda_pool_count();
    let new_count = count.checked_add(1)
      .ok_or_else(|| anyhow!("panda pool count overflow"))?;

    let mut bytes = Vec::with_capacity(32);
    bytes.extend_from_slice(&instance_id.block.to_le_bytes());
    bytes.extend_from_slice(&instance_id.tx.to_le_bytes());

    let bytes_vec = new_count.to_le_bytes().to_vec();
    let mut instance_pointer = self.panda_pool_pointer().select(&bytes_vec);
    instance_pointer.set(Arc::new(bytes));
    
    self.set_panda_pool_count(new_count);
    
    Ok(new_count)
  }

  fn pop_panda_from_pool(&self) -> Result<AlkaneId> {
    let count = self.panda_pool_count();
    if count == 0 {
      return Err(anyhow!("No pandas available in pool"));
    }

    let new_count = count.checked_sub(1)
      .ok_or_else(|| anyhow!("panda pool count underflow"))?;

    let instance_id = self.lookup_panda_pool_instance(count - 1)?;
    
    self.set_panda_pool_count(new_count);
    
    Ok(instance_id)
  }

  fn lookup_panda_pool_instance(&self, index: u128) -> Result<AlkaneId> {
    let bytes_vec = (index + 1).to_le_bytes().to_vec();
    let instance_pointer = self.panda_pool_pointer().select(&bytes_vec);
    
    let bytes = instance_pointer.get();
    if bytes.len() != 32 {
      return Err(anyhow!("Invalid panda pool instance data length"));
    }

    let block_bytes = &bytes[..16];
    let tx_bytes = &bytes[16..];

    let block = u128::from_le_bytes(block_bytes.try_into().unwrap());
    let tx = u128::from_le_bytes(tx_bytes.try_into().unwrap());

    Ok(AlkaneId { block, tx })
  }

  fn transaction_id(&self) -> Result<Txid> {
    Ok(
      consensus_decode::<Transaction>(&mut std::io::Cursor::new(self.transaction()))?
        .compute_txid(),
    )
  }

  fn has_tx_hash(&self, txid: &Txid) -> bool {
    StoragePointer::from_keyword("/tx-hashes/")
      .select(&txid.as_byte_array().to_vec())
      .get_value::<u8>()
      == 1
  }

  fn add_tx_hash(&self, txid: &Txid) -> Result<()> {
    StoragePointer::from_keyword("/tx-hashes/")
      .select(&txid.as_byte_array().to_vec())
      .set_value::<u8>(0x01);

    Ok(())
  }
}

declare_alkane! {
  impl AlkaneResponder for OCBTWCollection {
    type Message = OCBTWCollectionMessage;
  }
}
